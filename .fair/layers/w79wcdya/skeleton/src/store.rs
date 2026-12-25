//! The repository as gix holds it: this crate's ids, paths, kinds and modes
//! as gix's, a gix failure as a [`GitError`], and the one read of a commit's
//! facts (its tree, message, author and parents) that every read of history
//! takes them from. A public method takes the repository once, as a
//! [`Repo`], and passes it to the helpers it calls. Here too is the object
//! directory an opening's reads write to, the one place a call's gix and its
//! git runs learn where objects go, and its move into the store.

use std::fmt;
use std::ops::Deref;
use std::path::Path;
use std::sync::{Arc, PoisonError, RwLock, RwLockReadGuard};
use std::time::Duration;

use fair_form::{Format, Spells, Spelt};
use fair_os::{Disk, FileLock, HeldPath, WholeFile as _};
use gix::actor::Signature;
use gix::bstr::{BStr, ByteSlice as _};
use gix::objs::Write as _;

use crate::checkout::io;
use crate::form::Written;
use crate::{Cause, Git, GitError, GitWriter, LoggedCommit};
use fair_base::{CommitId, Has, Oid, TreeId, oid};

/// The failure of a gix call made to do `what`.
pub(crate) fn failed<E: std::error::Error + Send + Sync + 'static>(
    what: &'static str,
) -> impl FnOnce(E) -> GitError {
    todo!()
}

/// The gix id of `id`.
pub(crate) fn gix_id<K>(id: &Oid<K>) -> gix::ObjectId {
    todo!()
}

/// This crate's id of the object gix names `id`.
pub(crate) fn our_id<K>(id: &gix::oid) -> Oid<K> {
    todo!()
}

/// The kind gix names each object kind by: this crate's row of each.
pub(crate) struct GixKind(gix::objs::Kind);

impl Has<GixKind> for oid::object_kind::Commit {
    const FACTS: GixKind = GixKind(gix::objs::Kind::Commit);
}

impl Has<GixKind> for oid::object_kind::Tree {
    const FACTS: GixKind = GixKind(gix::objs::Kind::Tree);
}

impl Has<GixKind> for oid::object_kind::Blob {
    const FACTS: GixKind = GixKind(gix::objs::Kind::Blob);
}

/// The kind gix names `kind` by.
pub(crate) fn gix_kind(kind: oid::ObjectKind) -> gix::objs::Kind {
    todo!()
}

/// The value gix spells as `bytes`, or `None` for a name that is not UTF-8 or spells none.
pub(crate) fn spelt<T: Spells>(bytes: &BStr) -> Option<T> {
    todo!()
}

/// Someone's name and email, signed now.
fn now(name: &BStr, email: &BStr) -> Signature {
    todo!()
}

/// A commit's parents.
pub(crate) enum Parents {
    /// A root commit.
    Root,
    /// One parent.
    One(CommitId),
    /// A merge, its first parent first.
    Merge(Vec<CommitId>),
}

impl Parents {
    /// Every parent, the first first.
    pub(crate) fn all(&self) -> &[CommitId] {
        todo!()
    }

    /// Whether it is a merge, whose own diff counts for nothing.
    pub(crate) fn is_merge(&self) -> bool {
        todo!()
    }
}

/// What one commit holds, read once: its tree, its parents and its time,
/// and its message and author's name as a caller asks for them, from the
/// commit's bytes the read holds.
pub(crate) struct Facts<'r> {
    commit: gix::Commit<'r>,
    /// Its tree.
    pub(crate) tree: TreeId,
    /// Its parents.
    pub(crate) parents: Parents,
    /// When it was committed, in seconds since the epoch.
    pub(crate) time: i64,
}

impl Facts<'_> {
    /// Its message, trimmed, read as `M`.
    pub(crate) fn message<M: Format<Fault: std::error::Error + Send + Sync + 'static>>(
        &self,
    ) -> Result<M, GitError> {
        todo!()
    }

    /// Its author's name, trimmed, read as `A`.
    pub(crate) fn author<A: Format<Fault: std::error::Error + Send + Sync + 'static>>(
        &self,
    ) -> Result<A, GitError> {
        todo!()
    }

    /// The commit `commit` as a line's history holds it.
    pub(crate) fn logged<
        A: Format<Fault: std::error::Error + Send + Sync + 'static>,
        M: Format<Fault: std::error::Error + Send + Sync + 'static>,
    >(
        &self,
        commit: CommitId,
    ) -> Result<LoggedCommit<A, M>, GitError> {
        todo!()
    }
}

/// The facts of the commit `commit` names in `repo`: the one read of a
/// commit.
pub(crate) fn facts<'r>(
    repo: &'r gix::Repository,
    commit: &CommitId,
) -> Result<Facts<'r>, GitError> {
    todo!()
}

/// The tree `tree` names in `repo`.
pub(crate) fn find_tree<'r>(
    repo: &'r gix::Repository,
    tree: &TreeId,
) -> Result<gix::Tree<'r>, GitError> {
    todo!()
}

/// The author and the committer of a commit made now, as the repository's config names them.
pub(crate) fn authors(repo: &gix::Repository) -> Result<(Signature, Signature), GitError> {
    todo!()
}

/// The folder of a repository's common git directory that holds the object
/// directories of its openings, each held while its opening's process lives.
const OPENINGS: &str = "fair-openings";

/// The earlier folder of a repository's common git directory whose ended openings held an inner `lock` file.
const LEGACY_OPENINGS: &str = "fair-objects";

/// Removes ended openings left in `fair-objects`, and removes that folder once none remain.
fn sweep_legacy(common_dir: &Path) {
    todo!()
}

/// Where the objects an opening's reads make are.
#[derive(Debug)]
enum Objects {
    /// No object written yet; reads go straight to the repository's store without writing to `.git`.
    Clean,
    /// In the opening's own directory, not yet moved into the repository's store.
    Reading(OwnObjects),
    /// In the repository's store, where every handle writes now.
    Stored,
}

/// An opening's own object directory, in its repository's git directory,
/// whose alternate is the repository's store, so gix and the git binary read
/// both and write only it. Its opening's process holds it while it stands,
/// so the next opening's sweep removes it once that process ended without
/// removing it. It is removed when it drops.
struct OwnObjects {
    /// The directory.
    dir: HeldPath,
    /// The store over it, which gix reads and writes.
    store: Arc<gix::odb::Store>,
}

impl fmt::Debug for OwnObjects {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

impl OwnObjects {
    /// A new, empty object directory for an opening of `repo`, made once each directory a process left there has been removed.
    fn open(repo: &gix::Repository) -> Result<OwnObjects, GitError> {
        todo!()
    }

    /// Writes every object made here into the store of `into`.
    fn move_into(&self, into: &gix::Repository) -> Result<(), GitError> {
        todo!()
    }
}

/// One handle's repository as gix opened it, and where the objects of the
/// opening it belongs to are. Only this module reads them, so every call
/// reaches gix through a [`Repo`].
#[derive(Clone, Debug)]
pub(crate) struct Gix {
    repo: Arc<gix::ThreadSafeRepository>,
    objects: Arc<RwLock<Objects>>,
}

impl Gix {
    /// A new opening of `repo`, opening its own object directory lazily on the first write so read-only calls never write to `.git`.
    pub(crate) fn open(repo: gix::Repository) -> Gix {
        todo!()
    }

    /// The checkout `repo` of the same opening, its objects where this one's are.
    pub(crate) fn beside(&self, repo: gix::Repository) -> Gix {
        todo!()
    }

    /// This checkout's own git directory.
    pub(crate) fn git_dir(&self) -> &Path {
        todo!()
    }

    /// The git directory every checkout of the repository shares.
    pub(crate) fn common_dir(&self) -> &Path {
        todo!()
    }
}

/// One call's hold on the repository: gix's repository over where its
/// opening's objects are now, and a read of where they are, which the move
/// into the store waits on, so no call that has begun leaves an object
/// behind it.
pub(crate) struct Repo<'g> {
    git: &'g Git,
    objects: RwLockReadGuard<'g, Objects>,
    local: gix::Repository,
}

impl Deref for Repo<'_> {
    type Target = gix::Repository;

    fn deref(&self) -> &gix::Repository {
        todo!()
    }
}

impl<'g> Repo<'g> {
    /// The handle the call is made on.
    pub(crate) fn git(&self) -> &'g Git {
        todo!()
    }

    /// The object directory a run of the git binary writes to, while the opening's objects are not moved.
    pub(crate) fn own_dir(&self) -> Option<&Path> {
        todo!()
    }
}

impl Git {
    /// The repository for this call's reads, which a public method takes once and holds until it returns.
    pub(crate) fn local(&self) -> Repo<'_> {
        todo!()
    }

    /// The repository for a call that may write git objects, opening this opening's own object directory lazily on the first write before a writer moves objects into the store.
    pub(crate) fn local_writing(&self) -> Result<Repo<'_>, GitError> {
        todo!()
    }

    /// The writer of this repository, made under `claim`, the proof that this process is its checkout's one writer. Once every call in flight on its opening's handles has returned, it moves the objects they made into the store and removes their directory, and every handle writes to the store from then on.
    ///
    /// # Errors
    /// When the claim is on another checkout, which [`GitError::failure`] answers as a refusal, or the store does not write; nothing then changes where a handle writes.
    pub fn writer(&self, claim: &crate::Claim) -> Result<GitWriter, GitError> {
        todo!()
    }
}

impl GitWriter {
    /// Who a reflog names now: the committer the repository's config names, else the caller's identity.
    pub(crate) fn committer(&self, repo: &gix::Repository) -> Signature {
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use std::process::Command;
    use std::sync::mpsc;
    use std::thread;
    use std::time::{Duration, Instant};

    use fair_checkout::take_claim;
    use fair_form::Whole;
    use fair_os::{Disk, FileLock, Processes, Run, Runner as _, Scratch};

    use super::*;
    use crate::{EnvMark, GitCaller, Identity};

    fn caller() -> GitCaller {
        todo!()
    }

    fn init_repo() -> Scratch {
        todo!()
    }

    #[test]
    fn writer_takes_no_write_lock_once_objects_are_stored() {
        todo!()
    }

    #[test]
    fn writer_releases_objects_write_lock_before_dropping_held_path() {
        todo!()
    }

    #[test]
    fn opening_sweeps_ended_legacy_fair_objects_folder() {
        todo!()
    }

    #[test]
    fn read_only_open_does_not_create_openings_dir_until_first_write() {
        todo!()
    }
}
