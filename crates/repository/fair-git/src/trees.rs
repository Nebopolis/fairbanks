//! Trees and commits built, compared and merged: a tree written from a diff,
//! the diff of two trees with its renames and line counts, a patch shown or
//! applied, commits of trees, and the merge of two commits.

use fair_base::{BlobId, CommitId, Rename, RepoPath, TreeId};
use fair_form::{Print, Printout};

use crate::history::range;
use crate::patch::{Differ, FileChange, FileSide, changes};
use crate::store::{authors, facts, failed, gix_id, our_id, spelt};
use crate::{Diff, DiffText, FileMode, Git, GitError, Labels, Merged, PathRule, Stat, TreeFile};

/// The merge options every merge here takes: git's default rename tracking,
/// whatever the config says, and a merge that goes on past a conflict.
fn merge_options(repo: &gix::Repository) -> Result<gix::merge::tree::Options, GitError> {
    let options = repo
        .tree_merge_options()
        .map_err(failed("read the merge options"))?;
    let mut inner = gix::merge::plumbing::tree::Options::from(options);
    inner.rewrites = Some(gix::diff::Rewrites::default());
    inner.fail_on_conflict = None;
    Ok(inner.into())
}

/// The tree in `repo` of `base`, or of no files, with `changes` written over it.
pub(crate) fn write_tree(
    repo: &gix::Repository,
    base: Option<&gix::ObjectId>,
    changes: &Diff,
) -> Result<TreeId, GitError> {
    let base = base
        .copied()
        .unwrap_or_else(|| gix::ObjectId::empty_tree(repo.object_hash()));
    let mut editor = repo.edit_tree(base).map_err(failed("edit a tree"))?;
    for (path, file) in changes {
        match file {
            Some(file) => {
                editor
                    .upsert(path.as_str(), file.mode.kind(), gix_id(&file.blob))
                    .map_err(failed("edit a tree"))?;
            }
            None => {
                editor
                    .remove(path.as_str())
                    .map_err(failed("edit a tree"))?;
            }
        }
    }
    let tree = editor.write().map_err(failed("write a tree"))?;
    Ok(our_id(&tree))
}

/// The changes in `repo` from the tree `from` to `to`, by path.
pub(crate) fn diff(repo: &gix::Repository, from: &TreeId, to: &TreeId) -> Result<Diff, GitError> {
    let mut diff = Diff::new();
    for change in changes(repo, Some(from), to, false)? {
        let (from, to) = match change {
            FileChange::Added(to) => (None, Some(to)),
            FileChange::Removed(from) => (Some(from), None),
            FileChange::Changed { from, to, .. } => (Some(from), Some(to)),
        };
        if let Some(from) = from {
            diff.insert(from.path, None);
        }
        if let Some(FileSide { path, mode, id }) = to {
            let blob = our_id(&id);
            diff.insert(path, Some(TreeFile { mode, blob }));
        }
    }
    Ok(diff)
}

/// The newest commit both `a` and `b` reach in `repo`.
pub(crate) fn merge_base(
    repo: &gix::Repository,
    a: &CommitId,
    b: &CommitId,
) -> Result<Option<CommitId>, GitError> {
    let base = repo
        .merge_base(gix_id(a), gix_id(b))
        .map_err(failed("find a merge base"))?;
    Ok(base.map(|id| our_id(&id)))
}

/// The words of `labels` as gix names a merge's sides.
fn gix_labels(labels: Labels) -> gix::merge::blob::builtin_driver::text::Labels<'static> {
    gix::merge::blob::builtin_driver::text::Labels {
        ancestor: Some(labels.base.0.into()),
        current: Some(labels.ours.0.into()),
        other: Some(labels.theirs.0.into()),
    }
}

/// The merged tree of `outcome` written, with the paths that conflict.
fn merged(mut outcome: gix::merge::tree::Outcome<'_>) -> Result<Merged, GitError> {
    let how = gix::merge::tree::TreatAsUnresolved::git();
    let mut paths: Vec<RepoPath> = Vec::new();
    for conflict in outcome.conflicts.iter().filter(|c| c.is_unresolved(how)) {
        let (ours, theirs) = conflict.changes_in_resolution();
        paths.extend(
            [ours.location(), theirs.location()]
                .into_iter()
                .filter_map(spelt),
        );
    }
    paths.sort();
    paths.dedup();
    let tree = outcome
        .tree
        .write()
        .map_err(failed("write a merged tree"))?;
    Ok(Merged {
        tree: our_id(&tree),
        conflicting: paths,
    })
}

impl Merged {
    /// The merged tree, with conflict markers where its paths conflict.
    #[must_use]
    pub fn tree(&self) -> &TreeId {
        &self.tree
    }

    /// The paths that conflict, none for a clean merge.
    #[must_use]
    pub fn conflicting(&self) -> &[RepoPath] {
        &self.conflicting
    }
}

/// The changes `commit` made to its first parent's files, or to no files for a root commit, as its facts in `repo` say.
pub(crate) fn own_changes(
    repo: &gix::Repository,
    commit: &crate::store::Facts,
    renames: bool,
) -> Result<Vec<FileChange>, GitError> {
    let parent = match commit.parents.all().first() {
        Some(parent) => Some(facts(repo, parent)?.tree),
        None => None,
    };
    changes(repo, parent.as_ref(), &commit.tree, renames)
}

/// The line counts of each of `changes` in `repo`, under its new path.
pub(crate) fn counted(
    repo: &gix::Repository,
    changes: &[FileChange],
) -> Result<Vec<Stat>, GitError> {
    let mut differ = Differ::new(repo)?;
    let mut stats = Vec::new();
    for change in changes {
        let (added, removed) = differ.lines(change)?.counts().unzip();
        stats.push(Stat {
            path: change.path().clone(),
            added,
            removed,
        });
    }
    Ok(stats)
}

/// Writes the commit in `repo` of `tree` on `parents`, by `author` and `committer`.
fn write_commit(
    repo: &gix::Repository,
    tree: &TreeId,
    parents: &[&CommitId],
    message: &dyn Print,
    author: gix::actor::Signature,
    committer: gix::actor::Signature,
) -> Result<CommitId, GitError> {
    let printed = Printout::of(message).map_err(failed("print a commit message"))?;
    let mut bytes = Vec::new();
    printed
        .write_to(&mut bytes)
        .map_err(failed("print a commit message"))?;
    // A message ends at a line's end, as git's own commands write one.
    if !bytes.ends_with(b"\n") {
        bytes.push(b'\n');
    }
    let commit = gix::objs::Commit {
        tree: gix_id(tree),
        parents: parents.iter().map(|parent| gix_id(parent)).collect(),
        author,
        committer,
        encoding: None,
        message: bytes.into(),
        extra_headers: Vec::new(),
    };
    let id = repo
        .write_object(&commit)
        .map_err(failed("write a commit"))?;
    Ok(our_id(&id))
}

impl Git {
    /// The tree of `base`, or of no files, with `changes` written over it.
    ///
    /// # Errors
    /// When the store does not hold `base` or a blob `changes` names.
    pub fn write_tree(&self, base: Option<&TreeId>, changes: &Diff) -> Result<TreeId, GitError> {
        let repo = self.local_writing()?;
        write_tree(&repo, base.map(gix_id).as_ref(), changes)
    }

    /// The changes from one tree to another, by path.
    ///
    /// # Errors
    /// When the store does not hold a tree.
    pub fn diff(&self, from: &TreeId, to: &TreeId) -> Result<Diff, GitError> {
        diff(&self.local(), from, to)
    }

    /// Each path added, changed or removed from one tree to another.
    ///
    /// # Errors
    /// When the store does not hold a tree.
    pub fn file_changes(
        &self,
        from: &TreeId,
        to: &TreeId,
    ) -> Result<fair_base::FileChanges, GitError> {
        let mut out = fair_base::FileChanges::new();
        for change in changes(&self.local(), Some(from), to, false)? {
            match change {
                FileChange::Added(to) => out.record(to.path, fair_base::PathChange::Added),
                FileChange::Removed(from) => out.record(from.path, fair_base::PathChange::Removed),
                FileChange::Changed { from, to, .. } => {
                    if from.path == to.path {
                        out.record(to.path, fair_base::PathChange::Changed);
                    } else {
                        out.record(from.path, fair_base::PathChange::Removed);
                        out.record(to.path, fair_base::PathChange::Added);
                    }
                }
            }
        }
        Ok(out)
    }

    /// Each file git finds renamed from one tree to another.
    ///
    /// # Errors
    /// When the store does not hold a tree.
    pub fn renames(&self, from: &TreeId, to: &TreeId) -> Result<Vec<Rename>, GitError> {
        let found = changes(&self.local(), Some(from), to, true)?;
        Ok(found.iter().filter_map(FileChange::rename).collect())
    }

    /// The line counts of each path that differs from `from` to `to`, a renamed file under its new path, leaving out the paths `without` names.
    ///
    /// # Errors
    /// When the store does not hold a tree or a blob.
    pub fn stat(
        &self,
        from: &TreeId,
        to: &TreeId,
        without: &[PathRule],
    ) -> Result<Vec<Stat>, GitError> {
        let repo = self.local();
        let kept: Vec<FileChange> = (changes(&repo, Some(from), to, true)?.into_iter())
            .filter(|change| !without.iter().any(|rule| rule.holds(change.path())))
            .collect();
        counted(&repo, &kept)
    }

    /// The patch from one tree to another with renames found, as people read it, in one format whatever the user's config says.
    ///
    /// # Errors
    /// When the store does not hold a tree or a blob.
    pub fn patch_trees(&self, from: &TreeId, to: &TreeId) -> Result<DiffText, GitError> {
        let repo = self.local();
        let found = changes(&repo, Some(from), to, true)?;
        Ok(DiffText(Differ::new(&repo)?.patch(&found)?))
    }

    /// The patch of the file at `path` from the blob `from` to the blob `to`, as people read it.
    ///
    /// # Errors
    /// When the store does not hold a blob.
    pub fn patch_blobs(
        &self,
        path: &RepoPath,
        from: &BlobId,
        to: &BlobId,
    ) -> Result<DiffText, GitError> {
        let repo = self.local();
        let named = |blob: &BlobId| FileSide {
            path: path.clone(),
            mode: FileMode::File,
            id: gix_id(blob),
        };
        let change = FileChange::Changed {
            from: named(from),
            to: named(to),
            renamed: None,
        };
        Ok(DiffText(Differ::new(&repo)?.patch(&[change])?))
    }

    /// A commit of `tree` on `parents` with `message`, as the repository's config names its author.
    ///
    /// # Errors
    /// When the config names no author, or when the store does not write.
    pub fn commit_tree(
        &self,
        tree: &TreeId,
        parents: &[&CommitId],
        message: &dyn Print,
    ) -> Result<CommitId, GitError> {
        let repo = self.local_writing()?;
        let (author, committer) = authors(&repo)?;
        write_commit(&repo, tree, parents, message, author, committer)
    }

    /// A commit of `tree` on `parents` written by the caller's identity at a fixed date and unsigned, so the same inputs give the same commit.
    ///
    /// # Errors
    /// When the store does not write.
    pub fn commit_tree_fixed(
        &self,
        tree: &TreeId,
        parents: &[&CommitId],
        message: &dyn Print,
    ) -> Result<CommitId, GitError> {
        let identity = self.caller.identity;
        let fixed = gix::actor::Signature {
            name: identity.name.into(),
            email: identity.email.into(),
            time: gix::date::Time::new(0, 0),
        };
        let repo = self.local_writing()?;
        write_commit(&repo, tree, parents, message, fixed.clone(), fixed)
    }

    /// The newest commit both `a` and `b` reach.
    ///
    /// # Errors
    /// When the store does not hold a commit.
    pub fn merge_base(&self, a: &CommitId, b: &CommitId) -> Result<Option<CommitId>, GitError> {
        merge_base(&self.local(), a, b)
    }

    /// Whether `ancestor` is `commit` or reachable from it.
    ///
    /// # Errors
    /// When the store does not hold a commit.
    pub fn is_ancestor(&self, ancestor: &CommitId, commit: &CommitId) -> Result<bool, GitError> {
        if ancestor == commit {
            return Ok(true);
        }
        Ok(merge_base(&self.local(), ancestor, commit)?.as_ref() == Some(ancestor))
    }

    /// The three-way merge of the trees `ours` and `theirs` from the tree `base`, its conflict markers naming each side by `labels`.
    ///
    /// # Errors
    /// When the store does not hold a tree.
    pub fn merge(
        &self,
        base: &TreeId,
        ours: &TreeId,
        theirs: &TreeId,
        labels: Labels,
    ) -> Result<Merged, GitError> {
        let repo = self.local_writing()?;
        let options = merge_options(&repo)?;
        let outcome = repo
            .merge_trees(
                gix_id(base),
                gix_id(ours),
                gix_id(theirs),
                gix_labels(labels),
                options,
            )
            .map_err(failed("merge two trees"))?;
        merged(outcome)
    }

    /// The commit of `target`'s line that holds the work of `head`, by merge, squash or rebase.
    ///
    /// # Errors
    /// When the store does not hold a commit.
    pub fn merged_at(
        &self,
        head: &CommitId,
        target: &CommitId,
    ) -> Result<Option<CommitId>, GitError> {
        let repo = self.local();
        let Some(base) = merge_base(&repo, head, target)? else {
            return Ok(None);
        };
        let tree = facts(&repo, head)?.tree;
        let base_tree = facts(&repo, &base)?.tree;
        // A merge leaves the base at the head's tree.
        if base_tree == tree {
            return Ok(Some(base));
        }
        let mut differ = Differ::new(&repo)?;
        let ours = differ.identity(&changes(&repo, Some(&base_tree), &tree, false)?)?;
        let landed = identities(&repo, &mut differ, &base, target)?;
        // A squash makes the whole work's change in one commit.
        if let Some((commit, _)) = landed.iter().find(|(_, id)| *id == ours) {
            return Ok(Some(commit.clone()));
        }
        // A rebase makes each of the work's changes again; the last of them holds it all.
        let own = identities(&repo, &mut differ, &base, head)?;
        let at: Option<Vec<usize>> = (own.iter())
            .map(|(_, id)| landed.iter().position(|(_, landed)| landed == id))
            .collect();
        if let Some(last) = at.and_then(|at| at.into_iter().max()) {
            return Ok(landed.get(last).map(|(commit, _)| commit.clone()));
        }
        // Else the first commit since they forked whose files are the head's.
        for commit in range(&repo, Some(&base), target)? {
            if facts(&repo, &commit)?.tree == tree {
                return Ok(Some(commit));
            }
        }
        Ok(None)
    }
}

/// The identity of each non-merge commit in `repo` after `from` up to `to` that changes a file, oldest first.
fn identities(
    repo: &gix::Repository,
    differ: &mut Differ<'_>,
    from: &CommitId,
    to: &CommitId,
) -> Result<Vec<(CommitId, fair_base::Digest)>, GitError> {
    let mut out = Vec::new();
    for commit in range(repo, Some(from), to)? {
        let facts = facts(repo, &commit)?;
        if facts.parents.is_merge() {
            continue;
        }
        let changes = own_changes(repo, &facts, false)?;
        if !changes.is_empty() {
            out.push((commit, differ.identity(&changes)?));
        }
    }
    Ok(out)
}
