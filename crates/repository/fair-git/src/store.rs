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
    move |said| {
        GitError(Cause::Store {
            what,
            said: fair_base::Foreign::new(said),
        })
    }
}

/// The gix id of `id`.
pub(crate) fn gix_id<K>(id: &Oid<K>) -> gix::ObjectId {
    gix::ObjectId::from(*id.as_bytes())
}

/// This crate's id of the object gix names `id`.
pub(crate) fn our_id<K>(id: &gix::oid) -> Oid<K> {
    let mut digits = [0; oid::DIGEST];
    // A repository whose ids are not SHA-1 is refused when it opens, so every id fills the digest.
    for (to, from) in digits.iter_mut().zip(id.as_bytes()) {
        *to = *from;
    }
    Oid::from_bytes(digits)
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
    kind.facts::<GixKind>().0
}

/// The value gix spells as `bytes`, or `None` for a name that is not UTF-8 or spells none.
pub(crate) fn spelt<T: Spells>(bytes: &BStr) -> Option<T> {
    Spelt::<T>::read_bytes(bytes).ok().map(Spelt::into_inner)
}

/// Someone's name and email, signed now.
fn now(name: &BStr, email: &BStr) -> Signature {
    Signature {
        name: name.to_owned(),
        email: email.to_owned(),
        time: gix::date::Time::now_local_or_utc(),
    }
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
        match self {
            Parents::Root => &[],
            Parents::One(parent) => std::slice::from_ref(parent),
            Parents::Merge(parents) => parents,
        }
    }

    /// Whether it is a merge, whose own diff counts for nothing.
    pub(crate) fn is_merge(&self) -> bool {
        match self {
            Parents::Merge(_) => true,
            Parents::Root | Parents::One(_) => false,
        }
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
        let decoded = self.commit.decode().map_err(failed("read a commit"))?;
        M::read_bytes(decoded.message.trim()).map_err(failed("read a commit's message"))
    }

    /// Its author's name, trimmed, read as `A`.
    pub(crate) fn author<A: Format<Fault: std::error::Error + Send + Sync + 'static>>(
        &self,
    ) -> Result<A, GitError> {
        let decoded = self.commit.decode().map_err(failed("read a commit"))?;
        let author = decoded.author().map_err(failed("read a commit's author"))?;
        A::read_bytes(author.name.trim()).map_err(failed("read a commit's author"))
    }

    /// The commit `commit` as a line's history holds it.
    pub(crate) fn logged<
        A: Format<Fault: std::error::Error + Send + Sync + 'static>,
        M: Format<Fault: std::error::Error + Send + Sync + 'static>,
    >(
        &self,
        commit: CommitId,
    ) -> Result<LoggedCommit<A, M>, GitError> {
        Ok(LoggedCommit {
            commit,
            author: self.author()?,
            merge: self.parents.is_merge(),
            message: self.message()?,
        })
    }
}

/// The facts of the commit `commit` names in `repo`: the one read of a
/// commit.
pub(crate) fn facts<'r>(
    repo: &'r gix::Repository,
    commit: &CommitId,
) -> Result<Facts<'r>, GitError> {
    let found = match repo
        .try_find_object(gix_id(commit))
        .map_err(failed("read a commit"))?
    {
        Some(object) => object.try_into_commit().map_err(failed("read a commit"))?,
        None => {
            return Err(GitError(Cause::Missing {
                object: commit.object(),
            }));
        }
    };
    let (tree, mut parents) = {
        let decoded = found.decode().map_err(failed("read a commit"))?;
        let parents: Vec<CommitId> = decoded.parents().map(|id| our_id(&id)).collect();
        (our_id(&decoded.tree()), parents)
    };
    let parents = match parents.len() {
        0 => Parents::Root,
        1 => Parents::One(parents.remove(0)),
        _ => Parents::Merge(parents),
    };
    let time = found
        .time()
        .map_err(failed("read a commit's time"))?
        .seconds;
    Ok(Facts {
        commit: found,
        tree,
        parents,
        time,
    })
}

/// The tree `tree` names in `repo`.
pub(crate) fn find_tree<'r>(
    repo: &'r gix::Repository,
    tree: &TreeId,
) -> Result<gix::Tree<'r>, GitError> {
    match repo
        .try_find_object(gix_id(tree))
        .map_err(failed("read a tree"))?
    {
        Some(object) => object.try_into_tree().map_err(failed("read a tree")),
        None => Err(GitError(Cause::Missing {
            object: tree.object(),
        })),
    }
}

/// The author and the committer of a commit made now, as the repository's config names them.
pub(crate) fn authors(repo: &gix::Repository) -> Result<(Signature, Signature), GitError> {
    let author = repo
        .author()
        .ok_or(GitError(Cause::NoIdentity))?
        .map_err(failed("read the author"))?;
    let author = now(author.name, author.email);
    let committer = repo
        .committer()
        .ok_or(GitError(Cause::NoIdentity))?
        .map_err(failed("read the committer"))?;
    Ok((author, now(committer.name, committer.email)))
}

/// The folder of a repository's common git directory that holds the object
/// directories of its openings, each held while its opening's process lives.
const OPENINGS: &str = "fair-openings";

/// The earlier folder of a repository's common git directory whose ended openings held an inner `lock` file.
const LEGACY_OPENINGS: &str = "fair-objects";

/// Removes ended openings left in `fair-objects`, and removes that folder once none remain.
fn sweep_legacy(common_dir: &Path) {
    let legacy = common_dir.join(LEGACY_OPENINGS);
    if !Disk::is_folder(&legacy) {
        return;
    }
    let Ok(Some(_folder)) = FileLock::take(&legacy.join("lock"), Duration::ZERO) else {
        return;
    };
    let Ok(Some(entries)) = Disk::list(&legacy) else {
        return;
    };
    let mut kept = false;
    for entry in entries {
        let path = entry.path();
        if !Disk::is_folder(path) {
            continue;
        }
        if let Ok(Some(_ended)) = FileLock::take(&path.join("lock"), Duration::ZERO) {
            let _ = Disk::remove_dir(path);
        } else {
            kept = true;
        }
    }
    if !kept {
        let _ = Disk::remove_dir(&legacy);
    }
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
        f.debug_struct("OwnObjects")
            .field("dir", &self.dir.path())
            .finish_non_exhaustive()
    }
}

impl OwnObjects {
    /// A new, empty object directory for an opening of `repo`, made once each directory a process left there has been removed.
    fn open(repo: &gix::Repository) -> Result<OwnObjects, GitError> {
        let common = Disk::real(repo.common_dir());
        sweep_legacy(&common);
        let folder = common.join(OPENINGS);
        HeldPath::sweep(&folder);
        let dir = HeldPath::make_dir(&folder, &fair_base::fixed!(fair_os::DirPrefix, "open-"))?;
        let info = dir.path().join("info");
        Disk::make_dir(&info)?;
        let store_dir = repo.objects.store_ref().path();
        let mut alternate = (gix::path::into_bstr(Disk::real(store_dir)))
            .map_err(failed("name the store"))?
            .into_owned();
        alternate.push(b'\n');
        (info.join("alternates").as_path()).write_whole(&Written(&alternate))?;
        let store = gix::odb::Store::at_opts(
            dir.path().to_path_buf(),
            repo.object_hash(),
            &mut std::iter::empty(),
            gix::odb::store::init::Options::default(),
        )
        .map_err(|err| io(dir.path(), &err))?;
        Ok(OwnObjects {
            dir,
            store: Arc::new(store),
        })
    }

    /// Writes every object made here into the store of `into`.
    fn move_into(&self, into: &gix::Repository) -> Result<(), GitError> {
        let made = gix::odb::loose::Store::at(self.dir.path(), into.object_hash());
        let mut buf = Vec::new();
        for id in made.iter() {
            let id = id.map_err(failed("list the objects a read made"))?;
            let found =
                (made.try_find(&id, &mut buf)).map_err(failed("read an object a read made"))?;
            if let Some(object) = found {
                (into.objects)
                    .write_buf(object.kind, object.data)
                    .map_err(failed("store an object"))?;
            }
        }
        Ok(())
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
        sweep_legacy(&Disk::real(repo.common_dir()));
        Gix {
            repo: Arc::new(repo.into_sync()),
            objects: Arc::new(RwLock::new(Objects::Clean)),
        }
    }

    /// The checkout `repo` of the same opening, its objects where this one's are.
    pub(crate) fn beside(&self, repo: gix::Repository) -> Gix {
        Gix {
            repo: Arc::new(repo.into_sync()),
            objects: Arc::clone(&self.objects),
        }
    }

    /// This checkout's own git directory.
    pub(crate) fn git_dir(&self) -> &Path {
        self.repo.git_dir()
    }

    /// The git directory every checkout of the repository shares.
    pub(crate) fn common_dir(&self) -> &Path {
        (self.repo.common_dir.as_deref()).unwrap_or_else(|| self.repo.git_dir())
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
        &self.local
    }
}

impl<'g> Repo<'g> {
    /// The handle the call is made on.
    pub(crate) fn git(&self) -> &'g Git {
        self.git
    }

    /// The object directory a run of the git binary writes to, while the opening's objects are not moved.
    pub(crate) fn own_dir(&self) -> Option<&Path> {
        match &*self.objects {
            Objects::Reading(own) => Some(own.dir.path()),
            Objects::Clean | Objects::Stored => None,
        }
    }
}

impl Git {
    /// The repository for this call's reads, which a public method takes once and holds until it returns.
    pub(crate) fn local(&self) -> Repo<'_> {
        let objects = (self.gix.objects.read()).unwrap_or_else(PoisonError::into_inner);
        let local = match &*objects {
            Objects::Reading(own) => {
                let mut over = (*self.gix.repo).clone();
                over.objects = Arc::clone(&own.store);
                over.to_thread_local()
            }
            Objects::Clean | Objects::Stored => self.gix.repo.to_thread_local(),
        };
        Repo {
            git: self,
            objects,
            local,
        }
    }

    /// The repository for a call that may write git objects, opening this opening's own object directory lazily on the first write before a writer moves objects into the store.
    pub(crate) fn local_writing(&self) -> Result<Repo<'_>, GitError> {
        loop {
            let objects = (self.gix.objects.read()).unwrap_or_else(PoisonError::into_inner);
            match &*objects {
                Objects::Reading(own) => {
                    let mut over = (*self.gix.repo).clone();
                    over.objects = Arc::clone(&own.store);
                    let local = over.to_thread_local();
                    return Ok(Repo {
                        git: self,
                        objects,
                        local,
                    });
                }
                Objects::Stored => {
                    let local = self.gix.repo.to_thread_local();
                    return Ok(Repo {
                        git: self,
                        objects,
                        local,
                    });
                }
                Objects::Clean => {
                    drop(objects);
                    let mut write =
                        (self.gix.objects.write()).unwrap_or_else(PoisonError::into_inner);
                    if matches!(*write, Objects::Clean) {
                        let own = OwnObjects::open(&self.gix.repo.to_thread_local())?;
                        *write = Objects::Reading(own);
                    }
                }
            }
        }
    }

    /// The writer of this repository, made under `claim`, the proof that this process is its checkout's one writer. Once every call in flight on its opening's handles has returned, it moves the objects they made into the store and removes their directory, and every handle writes to the store from then on.
    ///
    /// # Errors
    /// When the claim is on another checkout, which [`GitError::failure`] answers as a refusal, or the store does not write; nothing then changes where a handle writes.
    pub fn writer(&self, claim: &crate::Claim) -> Result<GitWriter, GitError> {
        if claim.root() != self.root() {
            let claimed = claim.root().to_path_buf();
            return Err(GitError(Cause::ClaimElsewhere { claimed }));
        }
        if matches!(
            *(self.gix.objects.read()).unwrap_or_else(PoisonError::into_inner),
            Objects::Stored
        ) {
            return Ok(GitWriter { git: self.clone() });
        }
        let mut objects = (self.gix.objects.write()).unwrap_or_else(PoisonError::into_inner);
        let moved = match &*objects {
            Objects::Clean => {
                *objects = Objects::Stored;
                None
            }
            Objects::Reading(own) => {
                own.move_into(&self.gix.repo.to_thread_local())?;
                match std::mem::replace(&mut *objects, Objects::Stored) {
                    Objects::Reading(own) => Some(own),
                    Objects::Clean | Objects::Stored => None,
                }
            }
            Objects::Stored => None,
        };
        drop(objects);
        // Drop the held directory after releasing the objects write guard so reads never wait on a sweep lock.
        drop(moved);
        Ok(GitWriter { git: self.clone() })
    }
}

impl GitWriter {
    /// Who a reflog names now: the committer the repository's config names, else the caller's identity.
    pub(crate) fn committer(&self, repo: &gix::Repository) -> Signature {
        if let Some(Ok(named)) = repo.committer() {
            return now(named.name, named.email);
        }
        let identity = self.caller.identity;
        now(identity.name.into(), identity.email.into())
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
        GitCaller {
            mark: fair_base::fixed!(EnvMark, "FAIR_GIT_STORE_TEST"),
            identity: fair_base::fixed!(Identity, "Fixed <fixed@example.com>"),
            leaves_out: Vec::new(),
            bound: Duration::from_mins(1),
        }
    }

    fn init_repo() -> Scratch {
        let dir = Scratch::new().unwrap();
        let mut command = Command::new("git");
        command
            .arg("-C")
            .arg(dir.path())
            .args(["init", "-q", "-b", "main"]);
        let end = Processes
            .wait(Run::new(command, Duration::from_mins(1)))
            .unwrap();
        assert!(end.succeeded(), "{end}");
        dir
    }

    #[test]
    fn writer_takes_no_write_lock_once_objects_are_stored() {
        let dir = init_repo();
        let git = Git::open(dir.path(), caller()).unwrap();
        let claim = take_claim(dir.path()).unwrap().unwrap();
        let _first = git.writer(&claim).unwrap();

        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let (done_tx, done_rx) = mpsc::channel();

        thread::scope(|scope| {
            let read_git = git.clone();
            scope.spawn(move || {
                let _read = read_git.local();
                entered_tx.send(()).unwrap();
                release_rx.recv().unwrap();
            });
            entered_rx.recv().unwrap();

            let write_git = git.clone();
            let claim_ref = &claim;
            scope.spawn(move || {
                let _second = write_git.writer(claim_ref).unwrap();
                done_tx.send(()).unwrap();
            });

            assert!(
                done_rx.recv_timeout(Duration::from_secs(2)).is_ok(),
                "second writer call must not wait on an open read"
            );
            release_tx.send(()).unwrap();
        });
    }

    #[test]
    fn writer_releases_objects_write_lock_before_dropping_held_path() {
        let dir = init_repo();
        let git = Git::open(dir.path(), caller()).unwrap();
        let blob = git.write_blob(&Whole("hello\n".to_owned())).unwrap();
        let claim = take_claim(dir.path()).unwrap().unwrap();
        let openings = Disk::real(&git.common_dir()).join(OPENINGS);
        let folder_lock = FileLock::take(&openings.join("sweep.lock"), Duration::ZERO)
            .unwrap()
            .expect("sweep lock is free");

        let (done_tx, done_rx) = mpsc::channel();
        thread::scope(|scope| {
            let write_git = git.clone();
            let claim_ref = &claim;
            scope.spawn(move || {
                let _writer = write_git.writer(claim_ref).unwrap();
                done_tx.send(()).unwrap();
            });

            let deadline = Instant::now() + Duration::from_secs(2);
            while git.local().own_dir().is_some() {
                assert!(
                    Instant::now() < deadline,
                    "writer did not release the objects write lock before waiting on sweep.lock"
                );
                thread::sleep(Duration::from_millis(10));
            }
            let read = git.read::<Whole>(&blob).unwrap().present().unwrap();
            assert_eq!(read.map(|Whole(text)| text).as_deref(), Some("hello\n"));
            assert!(
                done_rx.try_recv().is_err(),
                "writer should still be waiting on sweep.lock while dropping HeldPath"
            );

            drop(folder_lock);
            assert!(done_rx.recv_timeout(Duration::from_secs(2)).is_ok());
        });
    }

    #[test]
    fn opening_sweeps_ended_legacy_fair_objects_folder() {
        let dir = init_repo();
        let legacy = dir.path().join(".git").join(LEGACY_OPENINGS);
        let ended = legacy.join("open-ended");
        Disk::make_dir(&ended).unwrap();
        ended.join("lock").mark().unwrap();

        let _git = Git::open(dir.path(), caller()).unwrap();
        assert!(!Disk::exists(&legacy));
    }

    #[test]
    fn read_only_open_does_not_create_openings_dir_until_first_write() {
        let dir = init_repo();
        let git = Git::open(dir.path(), caller()).unwrap();
        let openings = Disk::real(&git.common_dir()).join(OPENINGS);
        let _ = git.head().unwrap();
        assert!(
            !Disk::exists(&openings),
            "pure read-only open must not create fair-openings in .git"
        );
        assert!(git.local().own_dir().is_none());

        let blob = git.write_blob(&Whole("lazy\n".to_owned())).unwrap();
        assert!(
            Disk::exists(&openings),
            "first object write must lazily create fair-openings"
        );
        assert!(git.local().own_dir().is_some());
        let read = git.read::<Whole>(&blob).unwrap().present().unwrap();
        assert_eq!(read.map(|Whole(text)| text).as_deref(), Some("lazy\n"));
    }
}
