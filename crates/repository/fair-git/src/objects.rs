//! Objects and refs, read and written with gix: blobs, a tree's files, a
//! commit's message and parent, revisions, and refs read and moved in one
//! transaction that names each ref's value before it. A ref's kind is
//! compared as a value, and a ref that lost a race to another writer is
//! told apart from the store's other failures.

use std::collections::BTreeMap;

use fair_form::{FileOf, Format, Print, Printout, Sink};
use fair_os::{FileStream, WholeFile as _};

use crate::form::Written;
use gix::bstr::BString;
use gix::refs::file::transaction::prepare::{MustNotExist, ReferenceOutOfDate};
use gix::refs::transaction::{Change, LogChange, PreviousValue, RefEdit, RefLog};
use gix::refs::{FullName, Target, TargetRef};

use crate::gitlink::reach;
use crate::store::{facts, failed, find_tree, gix_id, gix_kind, our_id, spelt};
use crate::{
    Cause, FileMode, Git, GitError, GitWriter, Head, RefMove, RefMoveEnd, RefName, RefUnder,
    ReflogReason, Rev, TreeFile,
};
use fair_base::{BlobId, BranchName, CommitId, IdKind, Oid, RepoDir, RepoPath, TreeId};

/// The name gix takes for `name`, which git's own rules already checked.
fn full_name(name: &RefName) -> Result<FullName, GitError> {
    FullName::try_from(name.0.as_ref()).map_err(failed("name a ref"))
}

/// What gix expects a ref to hold before `was`.
fn expected(was: Option<&CommitId>) -> PreviousValue {
    match was {
        Some(was) => PreviousValue::MustExistAndMatch(Target::Object(gix_id(was))),
        None => PreviousValue::MustNotExist,
    }
}

/// The move of `moves` that did not hold what it expected, as gix's failed
/// transaction names it: a ref that held another value, one that exists
/// where it must not, or one that is gone where it must hold a commit.
fn moved_off(failure: &gix::Error, moves: &[RefMove]) -> Option<RefName> {
    let name: Vec<u8> = if let Some(out) = failure.downcast_any_ref::<ReferenceOutOfDate>() {
        out.full_name.to_vec()
    } else if let Some(there) = failure.downcast_any_ref::<MustNotExist>() {
        there.full_name.to_vec()
    } else if failure.classify().is_not_found() {
        failure
            .metadata()
            .find_map(|values| match values.get("reference")? {
                gix::error::MetadataValue::Bytes(bytes) => Some(bytes.clone()),
                gix::error::MetadataValue::String(text) => Some(text.clone().into_bytes()),
                _ => None,
            })?
    } else {
        return None;
    };
    moves.iter().find_map(|each| match each {
        RefMove::Move { name: held, .. } | RefMove::DeleteFrom { name: held, .. }
            if held.0.as_bytes() == name.as_slice() =>
        {
            Some(held.clone())
        }
        RefMove::Move { .. }
        | RefMove::DeleteFrom { .. }
        | RefMove::Point { .. }
        | RefMove::Delete { .. } => None,
    })
}

/// The kind of the object `id`, checked against the kind `K` names, for the ref `name`.
fn of_kind<K: IdKind>(
    repo: &gix::Repository,
    name: &RefName,
    id: gix::ObjectId,
) -> Result<Oid<K>, GitError> {
    if let Some(wanted) = K::KIND {
        let kind = repo.find_header(id).map_err(failed("read a ref"))?.kind();
        if kind != gix_kind(wanted) {
            return Err(GitError(Cause::WrongKind {
                name: name.clone(),
                wanted,
            }));
        }
    }
    Ok(our_id(&id))
}

/// The commit `name` holds in `repo`, or `None` when the ref is absent.
pub(crate) fn ref_commit(
    repo: &gix::Repository,
    name: &RefName,
) -> Result<Option<CommitId>, GitError> {
    ref_object(repo, name)
}

/// The object of the kind `K` that `name` holds in `repo`, or `None` when the ref is absent.
fn ref_object<K: IdKind>(
    repo: &gix::Repository,
    name: &RefName,
) -> Result<Option<Oid<K>>, GitError> {
    let found = repo
        .try_find_reference(name.0.as_ref())
        .map_err(failed("read a ref"))?;
    let Some(mut found) = found else {
        return Ok(None);
    };
    let id = found.peel_to_id().map_err(failed("read a ref"))?;
    of_kind(repo, name, id.detach()).map(Some)
}

/// The HEAD of `repo`, read at once.
pub(crate) fn head(repo: &gix::Repository) -> Result<Head, GitError> {
    let mut head = repo.head().map_err(failed("read HEAD"))?;
    let branch = (head.referent_name())
        .and_then(|name| spelt::<RefName>(name.as_bstr()))
        .and_then(|name| name.branch_name());
    let commit = head.try_peel_to_id().map_err(failed("read HEAD"))?;
    Ok(Head {
        commit: commit.map(|id| our_id(&id)),
        branch,
    })
}

/// Each file of `tree` in `repo` under `dir`, by its repository path: those of the submodule `dir` lies in, where it lies in one, and none of a submodule below it.
pub(crate) fn files_under(
    repo: &gix::Repository,
    tree: &TreeId,
    dir: &RepoDir,
) -> Result<BTreeMap<RepoPath, TreeFile>, GitError> {
    let reached = reach(repo, tree, dir)?;
    let Some(root) = reached.tree(repo)? else {
        return Ok(BTreeMap::new());
    };
    let mut files = BTreeMap::new();
    let walked = root
        .traverse()
        .breadthfirst
        .files()
        .map_err(failed("walk a tree"))?;
    for entry in walked {
        let Some(mode) = FileMode::of_entry(entry.mode) else {
            continue;
        };
        let Some(path) = spelt::<RepoPath>(entry.filepath.as_ref()) else {
            continue;
        };
        let blob = our_id(&entry.oid);
        files.insert(dir.join(&path), TreeFile { mode, blob });
    }
    Ok(files)
}

/// The file at `path` in `tree` in `repo`, a submodule's where `path` lies in one, or `None` when no file is there.
pub(crate) fn file_at(
    repo: &gix::Repository,
    tree: &TreeId,
    path: &RepoPath,
) -> Result<Option<TreeFile>, GitError> {
    reach(repo, tree, &path.dir())?.file(repo, path.file_name())
}

/// `blob` in `repo`, its bytes in gix's buffer.
pub(crate) fn find_blob<'r>(
    repo: &'r gix::Repository,
    blob: &BlobId,
) -> Result<gix::Blob<'r>, GitError> {
    let found = repo
        .try_find_object(gix_id(blob))
        .map_err(failed("read a blob"))?;
    let Some(object) = found else {
        return Err(GitError(Cause::Missing {
            object: blob.object(),
        }));
    };
    object.try_into_blob().map_err(failed("read a blob"))
}

impl Git {
    /// Stores `value` printed as a blob, streamed into the store.
    ///
    /// # Errors
    /// When the value does not print or the store does not write.
    pub fn write_blob(&self, value: &dyn Print) -> Result<BlobId, GitError> {
        let printed = Printout::of(value).map_err(failed("print a blob"))?;
        let repo = self.local_writing()?;
        let id = repo
            .write_blob_stream(printed)
            .map_err(failed("write a blob"))?;
        Ok(our_id(&id))
    }

    /// Stores the file `file` streams as a blob, whose bytes this crate never holds: a file a program or a person wrote, which the tool only moves.
    ///
    /// # Errors
    /// When the file does not read or the store does not write.
    pub fn write_file(&self, file: FileStream) -> Result<BlobId, GitError> {
        let repo = self.local_writing()?;
        let id = repo
            .write_blob_stream(file)
            .map_err(failed("write a blob"))?;
        Ok(our_id(&id))
    }

    /// Writes `blob` whole as the file at `path`, as a copy a person reads.
    ///
    /// # Errors
    /// When the store does not hold it, or the file does not write.
    pub fn write_out(&self, blob: &BlobId, path: &std::path::Path) -> Result<(), GitError> {
        let repo = self.local();
        Ok(path.write_whole(&Written(&find_blob(&repo, blob)?.data))?)
    }

    /// Hands `blob`'s bytes to `into`: the one read of a blob, which a revision's files and [`Git::read`] go through.
    fn open_blob(&self, blob: &BlobId, into: &mut Sink<'_>) -> Result<(), GitError> {
        let repo = self.local();
        into.take(&find_blob(&repo, blob)?.data);
        Ok(())
    }

    /// Hands the file at `path` in `tree` to `into`, read from the repository that holds it, a submodule's where `path` lies in one, and says whether a file is there: the one read of a tree's file by its path.
    ///
    /// # Errors
    /// When the store does not hold the tree or the file, or `path` lies in a submodule whose commit no repository here holds.
    pub fn open_at(
        &self,
        tree: &TreeId,
        path: &RepoPath,
        into: &mut Sink<'_>,
    ) -> Result<bool, GitError> {
        let repo = self.local();
        let reached = reach(&repo, tree, &path.dir())?;
        let Some(file) = reached.file(&repo, path.file_name())? else {
            return Ok(false);
        };
        into.take(&find_blob(reached.repo(&repo), &file.blob)?.data);
        Ok(true)
    }

    /// `blob` read as `F`.
    ///
    /// # Errors
    /// When the store does not hold it.
    pub fn read<F: Format>(&self, blob: &BlobId) -> Result<FileOf<F>, GitError> {
        F::read_by(|into| self.open_blob(blob, into).map(|()| true))
    }

    /// Whether the repository holds the object, which a rewrite and a gc can remove.
    #[must_use]
    pub fn has<K>(&self, oid: &Oid<K>) -> bool {
        self.local().has_object(gix_id(oid))
    }

    /// The commit a person's revision names.
    ///
    /// # Errors
    /// When no commit has that name.
    pub fn resolve(&self, rev: &Rev) -> Result<CommitId, GitError> {
        let repo = self.local();
        let none = || GitError(Cause::NoCommit { rev: rev.clone() });
        let id = repo.rev_parse_single(rev.0.as_str()).map_err(|_| none())?;
        let object = id.object().map_err(|_| none())?;
        let commit = object.peel_to_commit().map_err(|_| none())?;
        Ok(our_id(&commit.id))
    }

    /// HEAD: the commit it is at and the branch it is on, read at once.
    ///
    /// # Errors
    /// When HEAD does not read.
    pub fn head(&self) -> Result<Head, GitError> {
        head(&self.local())
    }

    /// The commit a ref holds, or `None` when the ref is absent.
    ///
    /// # Errors
    /// When the ref holds no commit, or when the ref does not read.
    pub fn ref_commit(&self, name: &RefName) -> Result<Option<CommitId>, GitError> {
        ref_commit(&self.local(), name)
    }

    /// The tree a ref holds, or `None` when the ref is absent. A name under `refs/worktree/` is this checkout's own.
    ///
    /// # Errors
    /// When the ref holds no tree, or when the ref does not read.
    pub fn ref_tree(&self, name: &RefName) -> Result<Option<TreeId>, GitError> {
        ref_object(&self.local(), name)
    }

    /// The refs under the directory `dir`, each with its steps below `dir` and the object of the kind `K` it holds.
    ///
    /// # Errors
    /// When a ref holds no object of that kind, or when the refs do not read.
    pub fn refs<K: IdKind>(&self, dir: &RefName) -> Result<Vec<RefUnder<K>>, GitError> {
        let repo = self.local();
        let prefix = format!("{}/", dir.0);
        let platform = repo.references().map_err(failed("list refs"))?;
        let mut found = Vec::new();
        for each in platform
            .prefixed(prefix.as_str())
            .map_err(failed("list refs"))?
        {
            let each = each.map_err(failed("list refs"))?;
            let TargetRef::Object(id) = each.target() else {
                continue;
            };
            // A ref this crate's rules would refuse holds nothing its callers wrote.
            let Some(name) = spelt::<RefName>(each.name().as_bstr()) else {
                continue;
            };
            let Some(steps) = name.steps_under(dir) else {
                continue;
            };
            let object = of_kind(&repo, &name, id.to_owned())?;
            found.push(RefUnder {
                name,
                steps,
                object,
            });
        }
        Ok(found)
    }

    /// The commit each remote's copy of `branch` is at, by the remotes the config names.
    ///
    /// # Errors
    /// When a remote's copy does not read.
    pub fn remote_tips(&self, branch: &BranchName) -> Result<Vec<CommitId>, GitError> {
        let repo = self.local();
        let mut tips = Vec::new();
        for remote in repo.remote_names() {
            let Some(name) = RefName::remote(&remote.to_string(), branch) else {
                continue;
            };
            tips.extend(ref_commit(&repo, &name)?);
        }
        Ok(tips)
    }

    /// The first parent of `commit`, or `None` for a root commit.
    ///
    /// # Errors
    /// When the store does not hold `commit`.
    pub fn parent(&self, commit: &CommitId) -> Result<Option<CommitId>, GitError> {
        Ok(facts(&self.local(), commit)?.parents.all().first().cloned())
    }

    /// Every parent of a commit, the first one first.
    ///
    /// # Errors
    /// When the store does not hold `commit`.
    pub fn parents(&self, commit: &CommitId) -> Result<Vec<CommitId>, GitError> {
        Ok(facts(&self.local(), commit)?.parents.all().to_vec())
    }

    /// The full message of a commit, trimmed, read as `M`.
    ///
    /// # Errors
    /// When the store does not hold `commit`, or its message is no `M`.
    pub fn message<M: Format<Fault: std::error::Error + Send + Sync + 'static>>(
        &self,
        commit: &CommitId,
    ) -> Result<M, GitError> {
        facts(&self.local(), commit)?.message()
    }

    /// The tree of a commit.
    ///
    /// # Errors
    /// When the store does not hold `commit`.
    pub fn tree_of(&self, commit: &CommitId) -> Result<TreeId, GitError> {
        Ok(facts(&self.local(), commit)?.tree)
    }

    /// The tree of a commit, or `None` when the store no longer holds it.
    ///
    /// # Errors
    /// When the store does not read.
    pub fn tree_if(&self, commit: &CommitId) -> Result<Option<TreeId>, GitError> {
        match facts(&self.local(), commit) {
            Ok(facts) => Ok(Some(facts.tree)),
            Err(GitError(Cause::Missing { .. })) => Ok(None),
            Err(other) => Err(other),
        }
    }

    /// Each file of a tree under `dir`, by its repository path, with its mode and blob, in path order: those of the submodule `dir` lies in, where it lies in one, and none of a submodule below it.
    ///
    /// # Errors
    /// When the store does not hold the tree, or `dir` lies in a submodule whose commit no repository here holds.
    pub fn files(
        &self,
        tree: &TreeId,
        dir: &RepoDir,
    ) -> Result<BTreeMap<RepoPath, TreeFile>, GitError> {
        files_under(&self.local(), tree, dir)
    }

    /// Whether a tree holds any file under `dir`, stopping at the first file found.
    ///
    /// # Errors
    /// When the store does not hold the tree, or `dir` lies in a submodule whose commit no repository here holds.
    pub fn has_files(&self, tree: &TreeId, dir: &RepoDir) -> Result<bool, GitError> {
        let repo = self.local();
        let reached = reach(&repo, tree, dir)?;
        let Some(root) = reached.tree(&repo)? else {
            return Ok(false);
        };
        let held_repo = reached.repo(&repo);
        let mut stack = vec![root];
        while let Some(current) = stack.pop() {
            for entry in current.iter() {
                let entry = entry.map_err(failed("walk a tree"))?;
                if spelt::<RepoPath>(entry.filename()).is_none() {
                    continue;
                }
                if FileMode::of_entry(entry.mode()).is_some() {
                    return Ok(true);
                }
                if entry.mode().is_tree() {
                    stack.push(find_tree(held_repo, &our_id(entry.oid()))?);
                }
            }
        }
        Ok(false)
    }

    /// The file at `path` in a tree, a submodule's where `path` lies in one, or `None` when no file is there.
    ///
    /// # Errors
    /// When the store does not hold the tree, or `path` lies in a submodule whose commit no repository here holds.
    pub fn file_at(&self, tree: &TreeId, path: &RepoPath) -> Result<Option<TreeFile>, GitError> {
        file_at(&self.local(), tree, path)
    }

    /// The directory of the submodule `dir` lies in within a tree, the innermost where submodules nest, whether or not `dir` is there; `None` where it lies in none.
    ///
    /// # Errors
    /// When the store does not hold the tree, or `dir` lies in a submodule whose commit no repository here holds.
    pub fn submodule(&self, tree: &TreeId, dir: &RepoDir) -> Result<Option<RepoDir>, GitError> {
        Ok(reach(&self.local(), tree, dir)?.held.map(|held| held.dir))
    }
}

impl RefMove {
    /// The ref it moves.
    fn name(&self) -> &RefName {
        match self {
            RefMove::Point { name, .. }
            | RefMove::Move { name, .. }
            | RefMove::Delete { name }
            | RefMove::DeleteFrom { name, .. } => name,
        }
    }

    /// What the ref holds once it moved, none when it is gone.
    fn target(&self) -> Option<Target> {
        match self {
            RefMove::Point { to, .. } => Some(Target::Object(gix_id(to))),
            RefMove::Move { to, .. } => Some(Target::Object(gix_id(to))),
            RefMove::Delete { .. } | RefMove::DeleteFrom { .. } => None,
        }
    }

    /// What it expects the ref to hold before.
    fn expects(&self) -> PreviousValue {
        match self {
            RefMove::Point { .. } | RefMove::Delete { .. } => PreviousValue::Any,
            RefMove::Move { was, .. } => expected(was.as_ref()),
            RefMove::DeleteFrom { was, .. } => expected(Some(was)),
        }
    }
}

/// The edit that brings the ref `name` to `to`, or deletes it for none, while it holds what `expected` says, its reflog saying `why`.
fn edit(
    name: &RefName,
    to: Option<Target>,
    expected: PreviousValue,
    why: ReflogReason,
) -> Result<RefEdit, GitError> {
    let change = match to {
        Some(new) => Change::Update {
            log: LogChange {
                mode: RefLog::AndReference,
                force_create_reflog: false,
                message: BString::from(why.0),
            },
            expected,
            new,
        },
        None => Change::Delete {
            expected,
            log: RefLog::AndReference,
        },
    };
    Ok(RefEdit {
        change,
        name: full_name(name)?,
        deref: false,
    })
}

/// What the ref `name` itself holds in `repo`, none when there is no such ref.
fn held(repo: &gix::Repository, name: &RefName) -> Result<Option<Target>, GitError> {
    let found = repo
        .try_find_reference(name.0.as_ref())
        .map_err(failed("read a ref"))?;
    Ok(found.map(|found| found.target().into_owned()))
}

/// Whether every move in `moves` already holds its target in `repo`.
fn already_at_target(repo: &gix::Repository, moves: &[RefMove]) -> Result<bool, GitError> {
    for each in moves {
        if held(repo, each.name())? != each.target() {
            return Ok(false);
        }
    }
    Ok(true)
}

impl GitWriter {
    /// Moves every ref of `moves` in one transaction, its reflog saying `why`: all move, or each that moved goes back. When every ref of `moves` already holds its target, it counts as moved.
    ///
    /// # Errors
    /// When a compare-and-swap move did not find its expected commit, or the store does not read or write. The error names each ref that moved and could not go back.
    pub fn move_refs(&self, moves: &[RefMove], why: ReflogReason) -> Result<(), GitError> {
        match move_refs(self, &self.local(), moves, why)? {
            RefMoveEnd::Moved => Ok(()),
            RefMoveEnd::Stale(name) => Err(GitError(Cause::RefMoved { name })),
        }
    }

    /// Moves every ref of `moves` in one transaction, its reflog saying `why`, mapping a stale compare-and-swap refusal through `on_stale` and any other git failure through `on_git`.
    ///
    /// # Errors
    /// `on_stale()` when a compare-and-swap move did not find its expected commit, or `on_git(err)` when the store does not read or write.
    pub fn move_refs_or<E>(
        &self,
        moves: &[RefMove],
        why: ReflogReason,
        on_git: impl FnOnce(GitError) -> E,
        on_stale: impl FnOnce() -> E,
    ) -> Result<(), E> {
        match move_refs(self, &self.local(), moves, why).map_err(on_git)? {
            RefMoveEnd::Moved => Ok(()),
            RefMoveEnd::Stale(_) => Err(on_stale()),
        }
    }
}

/// Moves every ref of `moves` in `repo` in one transaction, its reflog saying `why`. Gix moves one ref after another and takes none back when a later one fails, so a failed transaction is taken back here.
pub(crate) fn move_refs(
    git: &GitWriter,
    repo: &gix::Repository,
    moves: &[RefMove],
    why: ReflogReason,
) -> Result<RefMoveEnd, GitError> {
    if moves.is_empty() {
        return Ok(RefMoveEnd::Moved);
    }
    let mut edits = Vec::with_capacity(moves.len());
    let mut before = Vec::with_capacity(moves.len());
    for each in moves {
        edits.push(edit(each.name(), each.target(), each.expects(), why)?);
        before.push(held(repo, each.name())?);
    }
    let committer = git.committer(repo);
    let mut time = gix::date::parse::TimeBuf::default();
    let by = Some(committer.to_ref(&mut time));
    let Err(failure) = repo.edit_references_as(edits, by) else {
        return Ok(RefMoveEnd::Moved);
    };
    if let Some(name) = moved_off(&failure, moves) {
        if already_at_target(repo, moves)? {
            return Ok(RefMoveEnd::Moved);
        }
        return Ok(RefMoveEnd::Stale(name));
    }
    let mut stay = Vec::new();
    for (each, was) in moves.iter().zip(before).rev() {
        let (name, now) = (each.name(), each.target());
        if now == was {
            continue;
        }
        // Only a ref that holds what this transaction wrote goes back, never one another writer moved since.
        match held(repo, name) {
            Ok(holds) if holds != now => continue,
            Ok(_) | Err(_) => {}
        }
        let only = match now {
            Some(now) => PreviousValue::MustExistAndMatch(now),
            None => PreviousValue::MustNotExist,
        };
        let back = edit(name, was, only, why)?;
        if repo.edit_references_as([back], by).is_err() {
            stay.push(name.clone());
        }
    }
    if stay.is_empty() {
        return Err(failed("move refs")(failure));
    }
    Err(GitError(Cause::PartMoved {
        refs: stay,
        said: fair_base::Foreign::new(failure),
    }))
}
