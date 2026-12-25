//! A checkout's files. One private read and one private write turn a file
//! of the checkout into a blob and a blob into a file, each through the
//! repository's filter pipeline, and every public read and write here goes
//! through them: the tree of what a checkout holds now, its untracked and
//! edited files, its untracked files read once and stored, files git does
//! not track moved, its local exclude file, and a switch of its branch.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use fair_form::{Fault, Format, OneLine, Raw};
use fair_os::{Disk, FileStream, Scratch, WholeFile as _};
use gix::bstr::ByteSlice as _;
use gix::filter::plumbing::driver::apply::{Delay, MaybeDelayed};
use gix::filter::plumbing::pipeline::convert::{ToGitOutcome, ToWorktreeOutcome, to_worktree};

use std::os::unix::ffi::OsStrExt as _;

use crate::form::Written;
use crate::land::staged_in_the_way;
use crate::objects::{files_under, find_blob, head, ref_commit};
use crate::run::GitRun;
use crate::store::{facts, failed, our_id, spelt};
use crate::trees::diff;
use crate::walk::Walk;
use crate::{
    Cause, CheckoutFiles, Diff, FileMode, FileMove, Git, GitError, GitWriter, PathRule, RefMove,
    RefName, ReflogReason, TreeFile,
};
use fair_base::{BlobId, BranchName, ObjectId, RepoDir, RepoPath, TreeId};

/// A file operation on `path` failed.
pub(crate) fn io(path: &Path, err: &std::io::Error) -> GitError {
    GitError(Cause::Io {
        path: path.to_path_buf(),
        kind: err.kind(),
    })
}

/// What a checkout holds at a path that a [`FileMove`] names.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Held {
    /// What the move writes, already.
    Now,
    /// What the move is from.
    Was,
    /// Neither: a person edited it.
    Edited,
}

impl Held {
    /// Whether a person edited it.
    pub(crate) fn edited(self) -> bool {
        match self {
            Held::Edited => true,
            Held::Now | Held::Was => false,
        }
    }

    /// Whether it holds what the move is from, so the move writes it.
    pub(crate) fn was(self) -> bool {
        match self {
            Held::Was => true,
            Held::Now | Held::Edited => false,
        }
    }
}

impl FileMove {
    /// What the checkout holds, as the blob `held`, to this move.
    pub(crate) fn held(&self, held: Option<&BlobId>) -> Held {
        fn blob(file: Option<&TreeFile>) -> Option<&BlobId> {
            file.map(|file| &file.blob)
        }
        if held == blob(self.now.as_ref()) {
            Held::Now
        } else if held == blob(self.was.as_ref())
            || held.is_some_and(|held| self.earlier.contains(held))
        {
            Held::Was
        } else {
            Held::Edited
        }
    }

    /// The move that brings the file back to what it was.
    pub(crate) fn undone(&self) -> FileMove {
        FileMove {
            path: self.path.clone(),
            was: self.now.clone(),
            earlier: Vec::new(),
            now: self.was.clone(),
        }
    }
}

/// What a read of a checkout's edits makes of the blob of a file that differs.
#[derive(Clone, Copy, PartialEq, Eq)]
enum EditBlobs {
    /// Its id alone.
    Hashed,
    /// The blob, written.
    Stored,
}

/// A checkout's files as git reads them, and as a writer writes them:
/// through the repository's filter pipeline, which a person's attributes and
/// config drive.
pub(crate) struct CheckoutIo<'r> {
    root: &'r Path,
    repo: &'r gix::Repository,
    pipeline: gix::filter::Pipeline<'r>,
    index: gix::worktree::IndexPersistedOrInMemory,
}

impl<'r> CheckoutIo<'r> {
    /// The files of the checkout at `root` of `repo`.
    pub(crate) fn of(
        root: &'r Path,
        repo: &'r gix::Repository,
    ) -> Result<CheckoutIo<'r>, GitError> {
        let (pipeline, index) = repo
            .filter_pipeline(None)
            .map_err(failed("read the filters"))?;
        Ok(CheckoutIo {
            root,
            repo,
            pipeline,
            index,
        })
    }

    /// The file at `path` as git would store it, read once through the filters and streamed into its blob, which is hashed or written to the opening's own objects as `blobs` says; `None` when no file is there. An external filter's output has no length to hash it by as it streams, so it is written either way.
    fn read(&mut self, path: &RepoPath, blobs: EditBlobs) -> Result<Option<TreeFile>, GitError> {
        let file = self.root.join(path.as_str());
        let Some(facts) = Disk::facts(&file)? else {
            return Ok(None);
        };
        let mode = FileMode::of_facts(&facts);
        // A link is a file of git's, whatever it names.
        if !mode.is_symlink() && Disk::is_folder(&file) {
            return Ok(None);
        }
        let repo = self.repo;
        let hash = repo.object_hash();
        let blob = |bytes: &[u8]| match blobs {
            EditBlobs::Hashed => gix::objs::compute_hash(hash, gix::objs::Kind::Blob, bytes)
                .map_err(failed("hash a checkout's file")),
            EditBlobs::Stored => (repo.write_blob(bytes))
                .map(gix::Id::detach)
                .map_err(failed("write a blob")),
        };
        let id = if let Some(target) = facts.target() {
            let target = gix::path::into_bstr(target).map_err(failed("read a link's target"))?;
            blob(target.as_ref())?
        } else {
            let opened = FileStream::open(&file).map_err(|err| io(&file, &err))?;
            let converted = self
                .pipeline
                .convert_to_git(opened, Path::new(path.as_str()), &self.index)
                .map_err(failed("read a checkout's file through its filters"))?;
            match (converted, blobs) {
                (ToGitOutcome::Buffer(buffer), _) => blob(buffer)?,
                (ToGitOutcome::Unchanged(mut read), EditBlobs::Hashed) => {
                    gix::objs::compute_stream_hash(
                        hash,
                        gix::objs::Kind::Blob,
                        &mut read,
                        facts.len(),
                        &mut gix::progress::Discard,
                        &AtomicBool::new(false),
                    )
                    .map_err(failed("hash a checkout's file"))?
                }
                (ToGitOutcome::Unchanged(read), EditBlobs::Stored) => (repo
                    .write_blob_stream(read))
                .map(gix::Id::detach)
                .map_err(failed("write a blob"))?,
                (ToGitOutcome::Process(read), _) => (repo.write_blob_stream(read))
                    .map(gix::Id::detach)
                    .map_err(failed("write a blob"))?,
            }
        };
        Ok(Some(TreeFile {
            mode,
            blob: our_id(&id),
        }))
    }

    /// The blob of the file at `path` as git would store it, or `None`.
    pub(crate) fn blob(&mut self, path: &RepoPath) -> Result<Option<BlobId>, GitError> {
        Ok(self.read(path, EditBlobs::Hashed)?.map(|file| file.blob))
    }

    /// The file at `path` as git would store it, or `None`, its mode the index's where the repository's config says the disk keeps none.
    pub(crate) fn file(&mut self, path: &RepoPath) -> Result<Option<TreeFile>, GitError> {
        let Some(mut file) = self.read(path, EditBlobs::Hashed)? else {
            return Ok(None);
        };
        let keeps_modes = (self.repo.config_snapshot()).boolean("core.fileMode");
        if keeps_modes == Some(false)
            && let Some(staged) = self.staged(path)
        {
            file.mode = staged.mode;
        }
        Ok(Some(file))
    }

    /// The file the index holds at `path`, unconflicted, or `None`.
    pub(crate) fn staged(&self, path: &RepoPath) -> Option<TreeFile> {
        let entry = self.index.entry_by_path(path.as_str().into())?;
        Some(TreeFile {
            mode: FileMode::of_entry(entry.mode.to_tree_entry_mode()?)?,
            blob: our_id(&entry.id),
        })
    }

    /// The paths the index holds.
    pub(crate) fn tracked(&self) -> BTreeSet<&[u8]> {
        (self.index.entries().iter())
            .map(|entry| entry.path(&self.index).as_bytes())
            .collect()
    }

    /// The files the index holds, in path order; a submodule's link is none.
    pub(crate) fn staged_files(&self) -> impl Iterator<Item = RepoPath> + '_ {
        (self.index.entries().iter())
            .filter(|entry| entry.mode != gix::index::entry::Mode::COMMIT)
            .filter_map(|entry| spelt(entry.path(&self.index)))
    }

    /// Whether git keeps the file at `path` out of the checkout, as a sparse checkout does.
    pub(crate) fn is_skipped(&self, path: &RepoPath) -> bool {
        let skip = gix::index::entry::Flags::SKIP_WORKTREE;
        (self.index.entry_by_path(path.as_str().into()))
            .is_some_and(|entry| entry.flags.contains(skip))
    }

    /// The files the index holds that `named` names and HEAD's tree does not hold, as a person's `git add` of a new file leaves them, which git calls neither untracked nor committed.
    fn added(&self, named: impl Fn(&RepoPath) -> bool) -> Result<Vec<RepoPath>, GitError> {
        let mut added: Vec<RepoPath> = self.staged_files().filter(named).collect();
        if let Some(head) = head(self.repo)?.commit
            && !added.is_empty()
        {
            let committed = files_under(self.repo, &facts(self.repo, &head)?.tree, &RepoDir::TOP)?;
            added.retain(|path| !committed.contains_key(path));
        }
        Ok(added)
    }
}

/// The repository's local exclude file, which every checkout shares.
pub(crate) struct ExcludeFile {
    info: PathBuf,
}

impl ExcludeFile {
    pub(crate) fn of(git: &GitWriter) -> ExcludeFile {
        ExcludeFile {
            info: git.common_dir().join("info"),
        }
    }

    fn path(&self) -> PathBuf {
        self.info.join("exclude")
    }

    /// Its bytes, none when there is no file.
    fn bytes(&self) -> Result<Vec<u8>, GitError> {
        let file = self.path();
        let read = Disk::read::<Excludes>(&file).map_err(|err| io(&file, &err))?;
        let read = read.present().map_err(|_| {
            GitError(Cause::Io {
                path: file.clone(),
                kind: std::io::ErrorKind::InvalidData,
            })
        })?;
        Ok(read.map_or_else(Vec::new, |Excludes(bytes)| bytes))
    }

    /// Adds the line of each of `rules` it does not hold, in one write, and
    /// gives the lines it added.
    pub(crate) fn add(&self, rules: &[PathRule]) -> Result<Vec<String>, GitError> {
        let mut bytes = self.bytes()?;
        let mut added: Vec<String> = Vec::new();
        for line in rules.iter().map(PathRule::exclude_line) {
            if !bytes.lines().any(|held| held == line.as_bytes()) && !added.contains(&line) {
                added.push(line);
            }
        }
        if added.is_empty() {
            return Ok(added);
        }
        if !bytes.is_empty() && !bytes.ends_with(b"\n") {
            bytes.push(b'\n');
        }
        for line in &added {
            bytes.extend_from_slice(line.as_bytes());
            bytes.push(b'\n');
        }
        Disk::make_dir(&self.info)?;
        self.path().as_path().write_whole(&Written(&bytes))?;
        Ok(added)
    }

    /// Takes each of `lines` out, in one write.
    pub(crate) fn remove(&self, lines: &[String]) -> Result<(), GitError> {
        if lines.is_empty() {
            return Ok(());
        }
        let bytes = self.bytes()?;
        let kept: Vec<u8> = (bytes.lines())
            .filter(|held| !lines.iter().any(|line| line.as_bytes() == *held))
            .flat_map(|held| [held, b"\n"])
            .flatten()
            .copied()
            .collect();
        Ok(self.path().as_path().write_whole(&Written(&kept))?)
    }
}

/// The local exclude file's bytes, git's and a person's lines, which this crate adds lines to and takes its own out of as they are.
struct Excludes(Vec<u8>);

impl Format for Excludes {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<Excludes, Fault> {
        Ok(Excludes(raw.bytes().to_vec()))
    }
}

impl CheckoutFiles {
    /// Each file read, by path, with its mode and its blob.
    pub fn iter(&self) -> std::collections::btree_map::Iter<'_, RepoPath, TreeFile> {
        self.0.iter()
    }
}

impl<'a> IntoIterator for &'a CheckoutFiles {
    type Item = (&'a RepoPath, &'a TreeFile);
    type IntoIter = std::collections::btree_map::Iter<'a, RepoPath, TreeFile>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl Git {
    /// The tree of the checkout's files as they stand, untracked ones included and ignored ones left out, but for those `local` names and those a person staged; the checkout's index is not touched. Git's own add stores each file, through the same filters as every read here.
    ///
    /// # Errors
    /// When git fails.
    pub fn snapshot(&self, local: &[PathRule]) -> Result<TreeId, GitError> {
        let repo = self.local_writing()?;
        // An index of this read's own, outside the repository, which goes with it.
        let scratch = Scratch::new()?;
        let index = scratch.path().join("index");
        let start = match crate::objects::head(&repo)?.commit {
            Some(_) => "HEAD",
            None => "--empty",
        };
        repo.run_as(GitRun::new(&self.root, &["read-tree", start]).on_index(&index))?;
        repo.run_as(GitRun::new(&self.root, &["add", "-A", "--", "."]).on_index(&index))?;
        let mut kept = self.walk(&repo, Walk::Untracked(local))?;
        // The add leaves out a file an ignore rule hides, one the person staged by force among them.
        for path in CheckoutIo::of(&self.root, &repo)?.added(|_| true)? {
            let at = self.root.join(path.as_str());
            let is_link = Disk::facts(&at)?.is_some_and(|facts| facts.target().is_some());
            if is_link || Disk::is_file(&at) {
                kept.push(path);
            }
        }
        if !kept.is_empty() {
            let mut paths = Vec::new();
            for path in &kept {
                paths.extend_from_slice(path.as_str().as_bytes());
                paths.push(0);
            }
            let args = [
                "--literal-pathspecs",
                "add",
                "-f",
                "--pathspec-from-file=-",
                "--pathspec-file-nul",
            ];
            let fed = Written(&paths);
            repo.run_as(GitRun::new(&self.root, &args).on_index(&index).fed(&fed))?;
        }
        let printed = repo.run_as(GitRun::new(&self.root, &["write-tree"]).on_index(&index))?;
        match printed.read::<OneLine<TreeId>>() {
            Some(Ok(tree)) => Ok(tree.into_inner()),
            _ => Err(GitError(Cause::Unanswered {
                args: crate::run::Args::of(&["write-tree"]),
                printed: Box::new(printed),
            })),
        }
    }

    /// The untracked files `rules` name that the repository's own ignore files and the user's global one do not hide, leaving out the caller's folders, each read once as git would store it and streamed into a blob of the opening's own objects, which [`Git::read`] reads.
    ///
    /// # Errors
    /// When the checkout or a file does not read, or the blob does not write.
    pub fn read_untracked(&self, rules: &[PathRule]) -> Result<CheckoutFiles, GitError> {
        let repo = self.local_writing()?;
        let mut files = CheckoutIo::of(&self.root, &repo)?;
        let mut read = BTreeMap::new();
        for path in self.walk(&repo, Walk::Untracked(rules))? {
            if let Some(file) = files.read(&path, EditBlobs::Stored)? {
                read.insert(path, file);
            }
        }
        Ok(CheckoutFiles(read))
    }

    /// The files `within` names that the checkout holds otherwise than `tree` does, untracked and newly staged ones included, a missing one among them: the one rule of a checkout's file that differs from a tree. Each file is read once, and no object is written.
    ///
    /// # Errors
    /// When the store or a file does not read.
    pub fn edited(&self, tree: &TreeId, within: &[PathRule]) -> Result<Vec<RepoPath>, GitError> {
        let read = CheckoutFiles::default();
        let edits = self.edits(Some(tree), &[within], EditBlobs::Hashed, read)?;
        Ok(edits.into_keys().collect())
    }

    /// The files [`Git::edited`] finds against `tree` among the files each set of rules in `within` names, stored as git would store them, `None` for a file the checkout no longer holds: the diff that brings `tree` to the checkout within those rules. Each file is read once, and only those the diff holds are stored.
    ///
    /// # Errors
    /// When the store or a file does not read, or the store does not write.
    pub fn stored_edits(&self, tree: &TreeId, within: &[&[PathRule]]) -> Result<Diff, GitError> {
        let read = CheckoutFiles::default();
        self.edits(Some(tree), within, EditBlobs::Stored, read)
    }

    /// The files of `read`, and each other untracked or newly staged file `within` names, stored as git would store them: the diff that brings an empty tree to them. A file `read` holds is its blob already, so each file is read once.
    ///
    /// # Errors
    /// When the checkout or a file does not read, or the store does not write.
    pub fn store_untracked(
        &self,
        read: CheckoutFiles,
        within: &[PathRule],
    ) -> Result<Diff, GitError> {
        self.edits(None, &[within], EditBlobs::Stored, read)
    }

    /// The edits of the checkout against `tree` among the files every set
    /// of rules in `within` names, each file read once, or taken from `read`
    /// where it holds the file, its blob made as `blobs` says.
    fn edits(
        &self,
        tree: Option<&TreeId>,
        within: &[&[PathRule]],
        blobs: EditBlobs,
        CheckoutFiles(mut read): CheckoutFiles,
    ) -> Result<Diff, GitError> {
        let Some((first, rest)) = within.split_first() else {
            return Ok(Diff::new());
        };
        let named = |path: &RepoPath| {
            let holds = |rules: &[PathRule]| rules.iter().any(|rule| rule.holds(path));
            holds(first) && rest.iter().all(|rules| holds(rules))
        };
        let repo = match blobs {
            EditBlobs::Stored => self.local_writing()?,
            EditBlobs::Hashed => self.local(),
        };
        let held: BTreeMap<RepoPath, TreeFile> = match tree {
            Some(tree) => (files_under(&repo, tree, &RepoDir::TOP)?)
                .into_iter()
                .filter(|(path, _)| named(path))
                .collect(),
            None => BTreeMap::new(),
        };
        let mut paths: BTreeSet<RepoPath> = held.keys().cloned().collect();
        let untracked = self.walk(&repo, Walk::Untracked(first))?;
        paths.extend(untracked.into_iter().filter(|path| named(path)));
        paths.extend(read.keys().filter(|path| named(path)).cloned());
        let mut files = CheckoutIo::of(&self.root, &repo)?;
        paths.extend(files.added(|path| !held.contains_key(path) && named(path))?);
        let mut edits = Diff::new();
        for path in paths {
            let held = held.get(&path);
            let now = match read.remove(&path) {
                Some(file) => Some(file),
                None => files.read(&path, blobs)?,
            };
            if now.as_ref() != held {
                edits.insert(path, now);
            }
        }
        Ok(edits)
    }

    /// The checkout that has `branch` checked out, if any, its root as [`fair_checkout::Checkout::all`] names it.
    ///
    /// # Errors
    /// When the worktrees do not read.
    pub fn checkout_of(&self, branch: &BranchName) -> Result<Option<PathBuf>, GitError> {
        let wanted = RefName::branch(branch);
        let on = |repo: &gix::Repository| -> Result<bool, GitError> {
            let name = repo.head_name().map_err(failed("read a worktree's HEAD"))?;
            Ok(name.is_some_and(|name| name.as_bstr() == wanted.0.as_bytes().as_bstr()))
        };
        let repo = self.local();
        let main = repo.main_repo().map_err(failed("open the main checkout"))?;
        if on(&main)? {
            return Ok(main.workdir().map(Disk::real));
        }
        for linked in repo.worktrees().map_err(failed("list the worktrees"))? {
            let Ok(base) = linked.base() else {
                continue;
            };
            let Ok(opened) = linked.into_repo_with_possibly_inaccessible_worktree() else {
                continue;
            };
            if on(&opened)? {
                return Ok(Some(Disk::real(&base)));
            }
        }
        Ok(None)
    }
}

impl GitWriter {
    /// Writes each of `files` where the checkout still holds what it was, then points `record`, the refs that record what the checkout's files hold, in one transaction whose reflog says `why`. Gives the paths a person edited, which stay as they are.
    ///
    /// # Errors
    /// When the store does not hold a blob, a file does not read or write, or the store does not write.
    pub fn lay(
        &self,
        files: &[FileMove],
        record: &[(RefName, ObjectId)],
        why: ReflogReason,
    ) -> Result<Vec<RepoPath>, GitError> {
        let edited = self.move_files(files)?;
        let moves: Vec<RefMove> = record
            .iter()
            .map(|(name, to)| RefMove::Point {
                name: name.clone(),
                to: to.clone(),
            })
            .collect();
        self.move_refs(&moves, why)?;
        Ok(edited)
    }

    /// Writes each of `files` where the checkout still holds what it was, through the filters, and gives the paths a person edited, which stay as they are.
    fn move_files(&self, files: &[FileMove]) -> Result<Vec<RepoPath>, GitError> {
        let repo = self.local();
        let mut checkout = CheckoutIo::of(&self.root, &repo)?;
        let mut edited = Vec::new();
        for file in files {
            if self.moved(&mut checkout, file)?.edited() {
                edited.push(file.path.clone());
            }
        }
        Ok(edited)
    }

    /// Writes `file` where the checkout `checkout` reads still holds what it was. Gives how the checkout held it.
    pub(crate) fn moved(
        &self,
        checkout: &mut CheckoutIo<'_>,
        file: &FileMove,
    ) -> Result<Held, GitError> {
        let held = file.held(checkout.blob(&file.path)?.as_ref());
        if held.was() {
            self.write(checkout, &file.path, file.now.as_ref())?;
        }
        Ok(held)
    }

    /// Writes `file` at `path` of this writer's checkout through the filters `checkout` reads with, or removes the file when it is `None`.
    pub(crate) fn write(
        &self,
        checkout: &mut CheckoutIo<'_>,
        path: &RepoPath,
        file: Option<&TreeFile>,
    ) -> Result<(), GitError> {
        let at = self.root.join(path.as_str());
        let Some(file) = file else {
            return Ok(Disk::remove_file(&at)?);
        };
        let is_link = Disk::facts(&at)?.is_some_and(|at| at.target().is_some());
        if !file.mode.is_symlink() && !is_link {
            return self.write_at(checkout, path, file, &at);
        }
        // Neither a link nor what replaces one is written in place, so it is written beside and moved over it whole.
        let mut name = std::ffi::OsString::from(".fair-part-");
        name.push(at.file_name().unwrap_or_default());
        let beside = at.with_file_name(name);
        Disk::remove_file(&beside)?;
        let written = (self.write_at(checkout, path, file, &beside))
            .and_then(|()| Ok(Disk::rename(&beside, &at)?));
        if written.is_err() {
            let _ = Disk::remove_file(&beside);
        }
        written
    }

    /// Writes `file`, the checkout's file at `path`, at `at` in this writer's checkout, where no link is and no folder above it may be one.
    fn write_at(
        &self,
        checkout: &mut CheckoutIo<'_>,
        path: &RepoPath,
        file: &TreeFile,
        at: &Path,
    ) -> Result<(), GitError> {
        let stored = find_blob(checkout.repo, &file.blob)?;
        Disk::ensure_no_symlink_components(&self.root, at)?;
        if let Some(dir) = at.parent() {
            Disk::make_dir(dir)?;
        }
        if file.mode.is_symlink() {
            let target = std::ffi::OsStr::from_bytes(&stored.data);
            return Ok(Disk::link(at, Path::new(target))?);
        }
        let options = to_worktree::Options {
            can_delay: Delay::Forbid,
            ..Default::default()
        };
        let converted = checkout
            .pipeline
            .convert_to_worktree(&stored.data, path.as_str().into(), options)
            .map_err(failed("write a checkout's file through its filters"))?;
        match converted {
            ToWorktreeOutcome::Unchanged(bytes) | ToWorktreeOutcome::Buffer(bytes) => {
                at.write_whole(&Written(bytes))?;
            }
            ToWorktreeOutcome::Process(MaybeDelayed::Immediate(mut read)) => {
                at.copy_whole(&mut read)?;
            }
            // A delay was forbidden, so a filter that delays fails as git's own checkout would.
            ToWorktreeOutcome::Process(MaybeDelayed::Delayed(_)) => {
                return Err(GitError(Cause::FilterDelayed { path: path.clone() }));
            }
        }
        let bits = if file.mode.is_executable() {
            0o755
        } else {
            0o644
        };
        Ok(Disk::set_mode(at, bits)?)
    }

    /// Adds the line that hides what each of `rules` names to the repository's local exclude file, each once, in one write.
    ///
    /// # Errors
    /// When the file does not read or write.
    pub fn exclude(&self, rules: &[PathRule]) -> Result<(), GitError> {
        ExcludeFile::of(self).add(rules).map(drop)
    }

    /// Switches the checkout to `branch`, made at HEAD when it does not exist; uncommitted changes stay, and so does every file git does not track.
    ///
    /// # Errors
    /// When git fails, or refuses over a file in the way.
    pub fn switch(&self, branch: &BranchName) -> Result<(), GitError> {
        let repo = self.local();
        if let Some(to) = ref_commit(&repo, &RefName::branch(branch))? {
            if let Some(from) = head(&repo)?.commit {
                let changes = diff(&repo, &facts(&repo, &from)?.tree, &facts(&repo, &to)?.tree)?;
                let paths = staged_in_the_way(&CheckoutIo::of(&self.root, &repo)?, &changes);
                if !paths.is_empty() {
                    return Err(GitError(Cause::StagedInTheWay { paths }));
                }
            }
            // Git writes over an ignored file otherwise, which may be a person's only copy.
            repo.run(&[
                "switch",
                "--quiet",
                "--no-overwrite-ignore",
                branch.as_str(),
            ])?;
        } else {
            repo.run(&["switch", "--quiet", "-c", branch.as_str()])?;
        }
        Ok(())
    }
}
