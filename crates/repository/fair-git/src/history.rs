//! A line's history, walked with gix: its commits, what each changed by its
//! own diff, the commits that changed a path, and blame. Each commit's facts
//! come from the one read of a commit in `store`.

use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

use fair_form::Format;

use crate::objects::file_at;
use crate::patch::FileChange;
use crate::store::{Facts, facts, failed, gix_id, our_id};
use crate::trees::own_changes;
use crate::{BlamedLine, Cause, Git, GitError, LoggedCommit, TreeFile};
use fair_base::{CommitId, RepoPath, Unreadable};

/// A commit in a date-ordered walk: newer first, then the one found first.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Queued {
    time: i64,
    order: std::cmp::Reverse<usize>,
    id: CommitId,
}

/// What a walk of one path's commits keeps of a commit it met: its file at
/// the path, its parents and its time.
struct Met {
    held: Option<TreeFile>,
    parents: Vec<CommitId>,
    time: i64,
}

/// The commits in `repo` that `to` reaches and `from` does not, every one when `from` is `None`, oldest first, no parent before its children.
pub(crate) fn range(
    repo: &gix::Repository,
    from: Option<&CommitId>,
    to: &CommitId,
) -> Result<Vec<CommitId>, GitError> {
    use gix::traverse::commit::topo;
    // The walk gives a tip that is also an end.
    if from == Some(to) {
        return Ok(Vec::new());
    }
    let ends = from.map(gix_id).map(|end| [end]);
    let walk = topo::Builder::from_iters(&repo.objects, [gix_id(to)], ends)
        .sorting(topo::Sorting::TopoOrder)
        .build()
        .map_err(failed("walk the history"))?;
    let mut line = Vec::new();
    for info in walk {
        line.push(our_id(&info.map_err(failed("walk the history"))?.id));
    }
    line.reverse();
    Ok(line)
}

/// The commits in `repo` on `to`'s first-parent line, newest first, stopping before `from`.
fn first_parent_walk(
    repo: &gix::Repository,
    to: &CommitId,
    from: Option<&CommitId>,
    limit: Option<usize>,
) -> Result<Vec<CommitId>, GitError> {
    let walk = (repo.rev_walk([gix_id(to)]))
        .with_hidden(from.map(gix_id))
        .first_parent_only()
        .all()
        .map_err(failed("walk the history"))?;
    let mut line = Vec::new();
    for info in walk {
        if limit.is_some_and(|max| line.len() >= max) {
            break;
        }
        line.push(our_id(&info.map_err(failed("walk the history"))?.id));
    }
    Ok(line)
}

/// Each path `changes` touch, in path order, both names of a rename among them.
fn paths(changes: &[FileChange]) -> Vec<RepoPath> {
    let paths: BTreeSet<&RepoPath> = changes.iter().flat_map(FileChange::paths).collect();
    paths.into_iter().cloned().collect()
}

/// What a commit of these facts changed by its own diff: nothing for a merge.
fn own_paths(repo: &gix::Repository, commit: &Facts) -> Result<Vec<RepoPath>, GitError> {
    if commit.parents.is_merge() {
        return Ok(Vec::new());
    }
    Ok(paths(&own_changes(repo, commit, false)?))
}

impl Git {
    /// The commits `to` reaches and `from` does not, every one when `from` is `None`, oldest first and no parent before its children, each author's name read as `A` and each message as `M`.
    ///
    /// # Errors
    /// When the store does not hold a commit, or an author or a message does not read.
    pub fn log<
        A: Format<Fault: std::error::Error + Send + Sync + 'static>,
        M: Format<Fault: std::error::Error + Send + Sync + 'static>,
    >(
        &self,
        from: Option<&CommitId>,
        to: &CommitId,
    ) -> Result<Vec<LoggedCommit<A, M>>, GitError> {
        let repo = self.local();
        let line = range(&repo, from, to)?;
        line.into_iter()
            .map(|commit| facts(&repo, &commit)?.logged(commit))
            .collect()
    }

    /// The paths a commit changed from its first parent, or every path of a root commit.
    ///
    /// # Errors
    /// When the store does not hold the commit.
    pub fn paths_of(&self, commit: &CommitId) -> Result<Vec<RepoPath>, GitError> {
        let repo = self.local();
        Ok(paths(&own_changes(&repo, &facts(&repo, commit)?, false)?))
    }

    /// The `limit` newest commits `to` reaches that changed `path`, newest
    /// first, as git's log of a path finds them: a commit whose file is a
    /// parent's changed nothing, and the walk then follows that parent alone.
    ///
    /// # Errors
    /// When the store does not hold a commit.
    pub fn path_commits(
        &self,
        to: &CommitId,
        path: &RepoPath,
        limit: usize,
    ) -> Result<Vec<CommitId>, GitError> {
        let repo = self.local();
        // Each commit the walk meets, read once.
        let mut walked: BTreeMap<CommitId, Met> = BTreeMap::new();
        let meet = |walked: &mut BTreeMap<CommitId, Met>, id: &CommitId| -> Result<(), GitError> {
            if !walked.contains_key(id) {
                let facts = facts(&repo, id)?;
                let read = Met {
                    held: file_at(&repo, &facts.tree, path)?,
                    parents: facts.parents.all().to_vec(),
                    time: facts.time,
                };
                walked.insert(id.clone(), read);
            }
            Ok(())
        };
        let mut found = Vec::new();
        let mut queue = BinaryHeap::new();
        let mut seen = BTreeSet::new();
        let mut order = 0;
        let mut push = |queue: &mut BinaryHeap<Queued>, id: &CommitId, time: i64| {
            if seen.insert(id.clone()) {
                order += 1;
                queue.push(Queued {
                    time,
                    order: std::cmp::Reverse(order),
                    id: id.clone(),
                });
            }
        };
        push(&mut queue, to, 0);
        while let Some(Queued { id, .. }) = queue.pop() {
            if found.len() >= limit {
                break;
            }
            meet(&mut walked, &id)?;
            let parents = walked.get(&id).map(|commit| commit.parents.clone());
            for parent in parents.iter().flatten() {
                meet(&mut walked, parent)?;
            }
            let (Some(commit), Some(parents)) = (walked.get(&id), parents) else {
                continue;
            };
            let parents: Vec<(&CommitId, &Met)> = (parents.iter())
                .filter_map(|parent| Some((parent, walked.get(parent)?)))
                .collect();
            // The same file as a parent's: the commit changed nothing there.
            if let Some((parent, read)) = parents.iter().find(|(_, read)| read.held == commit.held)
            {
                push(&mut queue, parent, read.time);
                continue;
            }
            if commit.held.is_some() || !parents.is_empty() {
                found.push(id.clone());
            }
            for (parent, read) in parents {
                push(&mut queue, parent, read.time);
            }
        }
        Ok(found)
    }

    /// The `limit` newest commits on `to`'s first-parent line, each with the paths it changed; a merge changed none.
    ///
    /// # Errors
    /// When the store does not hold a commit.
    pub fn recent_paths(
        &self,
        to: &CommitId,
        limit: usize,
    ) -> Result<Vec<(CommitId, Vec<RepoPath>)>, GitError> {
        let repo = self.local();
        let mut recent = Vec::new();
        for commit in first_parent_walk(&repo, to, None, Some(limit))? {
            let changed = own_paths(&repo, &facts(&repo, &commit)?)?;
            recent.push((commit, changed));
        }
        Ok(recent)
    }

    /// The commit that last changed line `line` of `path` as `at` holds it, and the line read as `T`.
    ///
    /// # Errors
    /// When the file has no such line, when the line does not decode as `T`, which is the file's own fault, or when the store does not hold a commit.
    pub fn blame_line<T: Format<Fault: fair_base::TypedText<Ref: Into<fair_base::Cited>>>>(
        &self,
        at: &CommitId,
        path: &RepoPath,
        line: usize,
    ) -> Result<BlamedLine<T>, GitError> {
        let repo = self.local();
        let none = || {
            GitError(Cause::NoLine {
                path: path.clone(),
                line,
            })
        };
        let one = u32::try_from(line).map_err(|_| none())?;
        let ranges = gix::blame::BlameRanges::from_one_based_inclusive_range(one..=one)
            .map_err(|_| none())?;
        let options = gix::repository::blame_file::Options {
            diff_algorithm: Some(gix::diff::blob::Algorithm::Myers),
            ranges,
            since: None,
            rewrites: Some(gix::diff::Rewrites::default()),
        };
        let outcome = repo
            .blame_file(path.as_str().into(), gix_id(at), options)
            .map_err(failed("blame a line"))?;
        let Some((entry, lines)) = outcome.entries_with_lines().next() else {
            return Err(none());
        };
        let mut raw = lines.first().map_or(&[][..], |line| line.as_ref());
        while let Some(rest) = raw.strip_suffix(b"\n").or_else(|| raw.strip_suffix(b"\r")) {
            raw = rest;
        }
        let text = T::read_bytes(raw).map_err(|fault| {
            let why = Unreadable::undecodable(path, fair_base::said!(&fault));
            GitError(Cause::Unreadable(why))
        })?;
        Ok(BlamedLine {
            commit: our_id(&entry.commit_id),
            text,
        })
    }
}
