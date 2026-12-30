//! A tree's changes file by file: their line counts, a patch as people read
//! it, written from gix's hunks in git's format, the identity of the change
//! a patch makes, hashed from each changed line's kind and bytes as gix gives
//! them, and a person's git patch applied to a tree with `diffy`. A rename's
//! similarity is the score gix's rename detection gave.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Write as _;

use fair_base::{BlobId, Digest, Rename, RepoDir, RepoPath, TreeId};
use gix::bstr::BStr;
use gix::diff::blob::platform::prepare_diff::Operation;
use gix::diff::blob::unified_diff::{ConsumeHunk, ContextSize, DiffLineKind, HunkHeader};
use gix::diff::blob::{Algorithm, DiffLineStats, InternedInput, ResourceKind, UnifiedDiff};
use gix::object::tree::diff::ChangeDetached;

use fair_form::{Fault, Format, Raw};

use crate::form::GitText;
use crate::store::{failed, find_tree, gix_id, our_id, spelt};
use crate::trees::write_tree;
use crate::{Cause, Diff, FileMode, Git, GitError, Patch, PatchFault, PatchFaultKind, TreeFile};

/// One side of a file's change: its path, mode and object.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FileSide {
    pub(crate) path: RepoPath,
    pub(crate) mode: FileMode,
    pub(crate) id: gix::ObjectId,
}

/// One file's change between two trees: what it was, what it is, or both.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FileChange {
    /// A file added.
    Added(FileSide),
    /// A file removed.
    Removed(FileSide),
    /// A file changed, with the similarity in percent gix's rename detection gave, when it found the file renamed.
    Changed {
        from: FileSide,
        to: FileSide,
        renamed: Option<u32>,
    },
}

impl FileChange {
    /// The change from `from` to `to`, none where neither side is a file.
    fn of(
        from: Option<FileSide>,
        to: Option<FileSide>,
        renamed: Option<u32>,
    ) -> Option<FileChange> {
        Some(match (from, to) {
            (None, None) => return None,
            (None, Some(to)) => FileChange::Added(to),
            (Some(from), None) => FileChange::Removed(from),
            (Some(from), Some(to)) => FileChange::Changed { from, to, renamed },
        })
    }

    /// What the file was, none for a file added.
    pub(crate) fn from(&self) -> Option<&FileSide> {
        match self {
            FileChange::Added(_) => None,
            FileChange::Removed(from) | FileChange::Changed { from, .. } => Some(from),
        }
    }

    /// What the file is, none for a file removed.
    pub(crate) fn to(&self) -> Option<&FileSide> {
        match self {
            FileChange::Removed(_) => None,
            FileChange::Added(to) | FileChange::Changed { to, .. } => Some(to),
        }
    }

    /// The path it is known by now: its new path, or a removed file's.
    pub(crate) fn path(&self) -> &RepoPath {
        match self {
            FileChange::Removed(side)
            | FileChange::Added(side)
            | FileChange::Changed { to: side, .. } => &side.path,
        }
    }

    /// Each path it touches, both names of a rename among them.
    pub(crate) fn paths(&self) -> impl Iterator<Item = &RepoPath> {
        [self.from(), self.to()]
            .into_iter()
            .flatten()
            .map(|side| &side.path)
    }

    /// The rename it is, when git found its file renamed.
    pub(crate) fn rename(&self) -> Option<Rename> {
        match self {
            FileChange::Changed {
                from,
                to,
                renamed: Some(_),
            } => Some(Rename {
                from: from.path.clone(),
                to: to.path.clone(),
            }),
            FileChange::Changed { renamed: None, .. }
            | FileChange::Added(_)
            | FileChange::Removed(_) => None,
        }
    }
}

/// One side of a tree entry's change, when it is a file.
fn side(location: &BStr, mode: gix::objs::tree::EntryMode, id: gix::ObjectId) -> Option<FileSide> {
    Some(FileSide {
        path: spelt(location)?,
        mode: FileMode::of_entry(mode)?,
        id,
    })
}

/// A rename's similarity in percent, as git shows it: whole when gix found the two sides the same object.
fn percent(stats: Option<&DiffLineStats>) -> u32 {
    let Some(stats) = stats else { return 100 };
    let percent = (stats.similarity.clamp(0.0, 1.0) * 100.0).round();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a percent between 0 and 100"
    )]
    let percent = percent as u32;
    percent
}

/// The file change gix reports as `change`, or `None` for a directory or a
/// submodule's link, which are no file of this repository.
fn file_change(change: ChangeDetached) -> Option<FileChange> {
    let (from, to, renamed) = match change {
        ChangeDetached::Addition {
            location,
            entry_mode,
            id,
            ..
        } => (None, side(location.as_ref(), entry_mode, id), None),
        ChangeDetached::Deletion {
            location,
            entry_mode,
            id,
            ..
        } => (side(location.as_ref(), entry_mode, id), None, None),
        ChangeDetached::Modification {
            location,
            previous_entry_mode,
            previous_id,
            entry_mode,
            id,
        } => (
            side(location.as_ref(), previous_entry_mode, previous_id),
            side(location.as_ref(), entry_mode, id),
            None,
        ),
        ChangeDetached::Rewrite {
            source_location,
            source_entry_mode,
            source_id,
            location,
            entry_mode,
            id,
            copy,
            diff,
            ..
        } => {
            let to = side(location.as_ref(), entry_mode, id);
            // A copy leaves its source as it was, so only its new file changed.
            if copy {
                (None, to, None)
            } else {
                let from = side(source_location.as_ref(), source_entry_mode, source_id);
                (from, to, Some(percent(diff.as_ref())))
            }
        }
    };
    FileChange::of(from, to, renamed)
}

/// The changes of files in `repo` from the tree `from`, or no files, to `to`, with renames found when `renames`, in path order.
pub(crate) fn changes(
    repo: &gix::Repository,
    from: Option<&TreeId>,
    to: &TreeId,
    renames: bool,
) -> Result<Vec<FileChange>, GitError> {
    let old = from.map(|from| find_tree(repo, from)).transpose()?;
    let new = find_tree(repo, to)?;
    let rewrites = renames.then(gix::diff::Rewrites::default);
    let options = gix::diff::Options::default().with_rewrites(rewrites);
    let changes = repo
        .diff_tree_to_tree(old.as_ref(), Some(&new), options)
        .map_err(failed("diff two trees"))?;
    let mut files: Vec<FileChange> = changes.into_iter().filter_map(file_change).collect();
    files.sort_by(|a, b| a.path().cmp(b.path()));
    Ok(files)
}

/// One hunk: its header and each line's kind and bytes, as gix gave them.
pub(crate) struct Hunk {
    header: HunkHeader,
    lines: Vec<(DiffLineKind, Vec<u8>)>,
}

/// What a file's change says line by line.
pub(crate) enum Lines {
    /// One side is binary, so no line is counted.
    Binary,
    /// The lines added and removed, and the hunks with three lines of context.
    Text {
        added: usize,
        removed: usize,
        hunks: Vec<Hunk>,
    },
}

impl Lines {
    /// The lines added and removed, none where one side is binary.
    pub(crate) fn counts(&self) -> Option<(usize, usize)> {
        match self {
            Lines::Binary => None,
            Lines::Text { added, removed, .. } => Some((*added, *removed)),
        }
    }
}

/// Keeps each hunk as gix gives it.
struct Hunks(Vec<Hunk>);

impl ConsumeHunk for Hunks {
    type Out = Vec<Hunk>;

    fn consume_hunk(
        &mut self,
        header: HunkHeader,
        lines: &[(DiffLineKind, &[u8])],
    ) -> std::io::Result<()> {
        let lines = (lines.iter())
            .map(|(kind, line)| (*kind, line.to_vec()))
            .collect();
        self.0.push(Hunk { header, lines });
        Ok(())
    }

    fn finish(self) -> Vec<Hunk> {
        self.0
    }
}

/// Writes the first line of the patch of the file that is `from` before and `to` after.
fn header(from: &RepoPath, to: &RepoPath, out: &mut String) {
    let (from, to) = (written_name("a/", from), written_name("b/", to));
    let _ = writeln!(out, "diff --git {from} {to}");
}

/// `path` below `prefix` as git's patch names it: in quotes where it holds a quote, a backslash or a control character, each of them escaped.
fn written_name(prefix: &str, path: &RepoPath) -> String {
    let is_escaped = |c: char| matches!(c, '"' | '\\') || c.is_ascii_control();
    if !path.as_str().contains(is_escaped) {
        return format!("{prefix}{path}");
    }
    let mut out = format!("\"{prefix}");
    for c in path.as_str().chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            c if c.is_ascii_control() => {
                let _ = write!(out, "\\{:03o}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Writes `hunk` in git's unified format, its lines as their bytes.
fn write_hunk(hunk: &Hunk, out: &mut Vec<u8>) {
    // Git leaves out a range's length when it is one line.
    let range = |start: u32, len: u32| match len {
        1 => start.to_string(),
        _ => format!("{start},{len}"),
    };
    let header = hunk.header;
    let _ = writeln!(
        out,
        "@@ -{} +{} @@",
        range(header.before_hunk_start, header.before_hunk_len),
        range(header.after_hunk_start, header.after_hunk_len),
    );
    for (kind, line) in &hunk.lines {
        out.push(kind.to_prefix() as u8);
        out.extend_from_slice(line);
        if !line.ends_with(b"\n") {
            out.extend_from_slice(b"\n\\ No newline at end of file\n");
        }
    }
}

/// The blob diff of a repository, with git's default algorithm and no
/// conversion of a blob to text, whatever the config says.
pub(crate) struct Differ<'r> {
    repo: &'r gix::Repository,
    cache: gix::diff::blob::Platform,
}

impl<'r> Differ<'r> {
    /// The blob diff of `repo`.
    pub(crate) fn new(repo: &'r gix::Repository) -> Result<Differ<'r>, GitError> {
        let mut cache = repo
            .diff_resource_cache_for_tree_diff()
            .map_err(failed("diff blobs"))?;
        cache.options.algorithm = Some(Algorithm::Myers);
        cache.options.skip_internal_diff_if_external_is_configured = false;
        Ok(Differ { repo, cache })
    }

    /// What `change` says line by line.
    pub(crate) fn lines(&mut self, change: &FileChange) -> Result<Lines, GitError> {
        let null = gix::ObjectId::null(self.repo.object_hash());
        let sides = [
            (change.from(), ResourceKind::OldOrSource),
            (change.to(), ResourceKind::NewOrDestination),
        ];
        let path = change.path().as_str();
        for (side, kind) in sides {
            let (id, mode) = side.map_or((null, FileMode::File), |side| (side.id, side.mode));
            let at = side.map_or(path, |side| side.path.as_str());
            self.cache
                .set_resource(id, mode.kind(), at.into(), kind, &self.repo.objects)
                .map_err(gix::Error::from)
                .map_err(failed("read a blob to diff"))?;
        }
        let outcome = (self.cache.prepare_diff())
            .map_err(gix::Error::from)
            .map_err(failed("diff blobs"))?;
        if !matches!(outcome.operation, Operation::InternalDiff { .. }) {
            return Ok(Lines::Binary);
        }
        let input = InternedInput::new(outcome.old.intern_source(), outcome.new.intern_source());
        let diff = gix::diff::blob::diff_with_slider_heuristics(Algorithm::Myers, &input);
        let hunks = UnifiedDiff::new(
            &diff,
            &input,
            Hunks(Vec::new()),
            ContextSize::symmetrical(3),
        )
        .consume()
        .map_err(failed("write a diff's hunks"))?;
        Ok(Lines::Text {
            added: diff.count_additions() as usize,
            removed: diff.count_removals() as usize,
            hunks,
        })
    }

    /// The patch of `changes`, in git's format as people read it.
    pub(crate) fn patch(&mut self, changes: &[FileChange]) -> Result<String, GitError> {
        let mut out = String::new();
        for change in changes {
            self.write(change, &mut out)?;
        }
        Ok(out)
    }

    /// Writes the patch of one file's change.
    fn write(&mut self, change: &FileChange, out: &mut String) -> Result<(), GitError> {
        let mut same = None;
        match change {
            FileChange::Added(to) => {
                header(&to.path, &to.path, out);
                let _ = writeln!(out, "new file mode {}", to.mode.git());
            }
            FileChange::Removed(from) => {
                header(&from.path, &from.path, out);
                let _ = writeln!(out, "deleted file mode {}", from.mode.git());
            }
            FileChange::Changed { from, to, renamed } => {
                header(&from.path, &to.path, out);
                if from.mode == to.mode {
                    same = Some(to.mode);
                } else {
                    let _ = writeln!(
                        out,
                        "old mode {}\nnew mode {}",
                        from.mode.git(),
                        to.mode.git()
                    );
                }
                if let Some(similarity) = renamed {
                    let _ = writeln!(
                        out,
                        "similarity index {similarity}%\nrename from {}\nrename to {}",
                        written_name("", &from.path),
                        written_name("", &to.path)
                    );
                }
            }
        }
        let short = |side: Option<&FileSide>| {
            side.map_or_else(
                || "0".repeat(7),
                |side| side.id.to_hex_with_len(7).to_string(),
            )
        };
        if change.from().map(|s| s.id) == change.to().map(|s| s.id) {
            return Ok(());
        }
        let same = same.map_or_else(String::new, |mode| format!(" {}", mode.git()));
        let _ = writeln!(
            out,
            "index {}..{}{same}",
            short(change.from()),
            short(change.to())
        );
        let name = |side: Option<&FileSide>, prefix: &str| {
            side.map_or_else(
                || "/dev/null".to_owned(),
                |side| written_name(prefix, &side.path),
            )
        };
        let (from, to) = (name(change.from(), "a/"), name(change.to(), "b/"));
        let binary = |out: &mut String| {
            let _ = writeln!(out, "Binary files {from} and {to} differ");
        };
        match self.lines(change)? {
            Lines::Binary => binary(out),
            Lines::Text { hunks, .. } if !hunks.is_empty() => {
                let mut written = Vec::new();
                for hunk in &hunks {
                    write_hunk(hunk, &mut written);
                }
                // A file whose lines are not UTF-8 is no text, so it shows as binary.
                match GitText::read_bytes(&written) {
                    Ok(GitText(text)) => {
                        let _ = writeln!(out, "--- {from}\n+++ {to}");
                        out.push_str(&text);
                    }
                    Err(_) => binary(out),
                }
            }
            Lines::Text { .. } => {}
        }
        Ok(())
    }

    /// The identity of the change `changes` make: each file's path and the
    /// lines it adds and removes, with whitespace and line numbers left out,
    /// so the same change made on another base has the same identity.
    pub(crate) fn identity(&mut self, changes: &[FileChange]) -> Result<Digest, GitError> {
        let mut bytes = Vec::new();
        let mut sorted: Vec<&FileChange> = changes.iter().collect();
        sorted.sort_by(|a, b| a.path().cmp(b.path()));
        for change in sorted {
            bytes.push(0);
            bytes.extend_from_slice(change.path().as_str().as_bytes());
            bytes.push(b'\n');
            match self.lines(change)? {
                Lines::Binary => {
                    for side in [change.from(), change.to()] {
                        let id = side.map(|side| side.id.to_string());
                        bytes.extend_from_slice(id.unwrap_or_default().as_bytes());
                        bytes.push(b'\n');
                    }
                }
                Lines::Text { hunks, .. } => {
                    let lines = (hunks.iter().flat_map(|hunk| &hunk.lines))
                        .filter(|(kind, _)| *kind != DiffLineKind::Context);
                    for (kind, line) in lines {
                        bytes.push(kind.to_prefix() as u8);
                        bytes.extend(line.iter().filter(|b| !b.is_ascii_whitespace()));
                        bytes.push(b'\n');
                    }
                }
            }
        }
        Ok(Digest::of(&bytes))
    }
}

/// A person's patch is read whole at its edge: it reads only when every file it changes names a repository path and changes text.
impl Format for Patch {
    type Fault = PatchFault;

    fn read(raw: Raw<'_>) -> Result<Patch, PatchFault> {
        let written = raw.text()?;
        for file in patched_files(written) {
            file?;
        }
        Ok(Patch(written.to_owned()))
    }
}

/// A patch a text does not read as.
impl From<Fault> for PatchFault {
    fn from(fault: Fault) -> PatchFault {
        PatchFault(PatchFaultKind::Unread {
            said: fair_base::Foreign::new(fault),
        })
    }
}

/// A patch travels as the text it was read from.
impl From<Patch> for String {
    fn from(patch: Patch) -> String {
        patch.0
    }
}

/// A patch that travelled is read again where it arrives.
impl TryFrom<String> for Patch {
    type Error = PatchFault;

    fn try_from(written: String) -> Result<Patch, PatchFault> {
        Patch::read_bytes(written.as_bytes())
    }
}

/// One file of a person's patch, as its header names it, with its text hunks.
struct PatchedFile<'p> {
    /// The file it reads, when it reads one.
    read: Option<RepoPath>,
    /// The file it writes, when it leaves one.
    write: Option<RepoPath>,
    /// Whether the file it reads goes.
    gone: bool,
    /// The mode its header names.
    mode: Option<FileMode>,
    hunks: diffy::Patch<'p, str>,
}

/// A path a patch's header names, as a repository path.
fn named(path: &str) -> Result<RepoPath, PatchFault> {
    path.parse::<RepoPath>()
        .map_err(|why| PatchFault(PatchFaultKind::NoPath(why)))
}

/// The names a patch's `diff --git` lines give, one line a file, in the order `diffy` reads the files.
fn headers(written: &str) -> impl Iterator<Item = &str> {
    // A mail's own text comes before its first `---` line, which `diffy` skips too.
    let patch = (written.strip_prefix("From "))
        .and_then(|mail| mail.split_once("\n---\n"))
        .map_or(written, |(_, patch)| patch);
    patch
        .lines()
        .filter_map(|line| line.strip_prefix("diff --git "))
}

/// How many folders the patch puts before each path of `operation`, whose `diff --git` line names `header`: git's `a/` and `b/`, or others of a person's config, which can leave them out too. The two names of one file are the same only where nothing is put before them.
fn put_before(header: &str, operation: &diffy::patch_set::FileOperation<'_, str>) -> usize {
    use diffy::patch_set::FileOperation;
    let bare = match operation {
        // Git writes these two paths with nothing before them.
        FileOperation::Rename { .. } | FileOperation::Copy { .. } => true,
        FileOperation::Delete(_) | FileOperation::Create(_) => {
            let half = header.len() / 2;
            header.get(..half) == header.get(half + 1..)
        }
        FileOperation::Modify { original, modified } => {
            let below = |path: &str| path.split_once('/').map(|(_, below)| below.to_owned());
            let named = original.starts_with("a/") && modified.starts_with("b/");
            original == modified || !(named || below(original) == below(modified))
        }
    };
    usize::from(!bare)
}

/// Each file of the patch `written`.
fn patched_files(written: &str) -> impl Iterator<Item = Result<PatchedFile<'_>, PatchFault>> {
    use diffy::patch_set::{FileOperation, ParseOptions, PatchKind, PatchSet};
    let mut headers = headers(written);
    PatchSet::parse(written, ParseOptions::gitdiff()).map(move |file| {
        let file = file.map_err(|why| {
            PatchFault(PatchFaultKind::Unread {
                said: fair_base::Foreign::new(why),
            })
        })?;
        let steps = put_before(headers.next().unwrap_or_default(), file.operation());
        // The file it is of, the file it reads, the file it writes, and whether the read one goes.
        let (of, read, write, gone) = match file.operation().strip_prefix(steps) {
            FileOperation::Delete(path) => {
                let path = named(&path)?;
                (path.clone(), Some(path), None, true)
            }
            FileOperation::Create(path) => {
                let path = named(&path)?;
                (path.clone(), None, Some(path), false)
            }
            FileOperation::Modify { original, modified } => {
                let modified = named(&modified)?;
                (
                    modified.clone(),
                    Some(named(&original)?),
                    Some(modified),
                    true,
                )
            }
            FileOperation::Rename { from, to } => {
                let to = named(&to)?;
                (to.clone(), Some(named(&from)?), Some(to), true)
            }
            FileOperation::Copy { from, to } => {
                let to = named(&to)?;
                (to.clone(), Some(named(&from)?), Some(to), false)
            }
        };
        let mode = file.new_mode().copied().map(FileMode::of_patch);
        let PatchKind::Text(hunks) = file.into_patch() else {
            return Err(PatchFault(PatchFaultKind::Binary { path: of }));
        };
        Ok(PatchedFile {
            read,
            write,
            gone,
            mode,
            hunks,
        })
    })
}

impl PatchedFile<'_> {
    /// Whether the patch takes the file at `path` away from there.
    fn frees(&self, path: &RepoPath) -> bool {
        self.gone && self.read.as_ref() == Some(path) && self.write.as_ref() != Some(path)
    }

    /// The file's bytes after its hunks, over `before`, as the file at `path`.
    fn applied(&self, before: &[u8], path: &RepoPath) -> Result<Vec<u8>, GitError> {
        let hunks = self.hunks.to_string();
        let hunks =
            diffy::Patch::from_bytes(hunks.as_bytes()).map_err(|why| unapplied(path, why))?;
        diffy::apply_bytes(before, &hunks).map_err(|why| unapplied(path, why))
    }
}

/// The refusal of a patch at the file at `path`, for `why`.
fn unapplied(path: &RepoPath, why: impl std::error::Error + Send + Sync + 'static) -> GitError {
    GitError(Cause::PatchRefused(PatchFault(PatchFaultKind::Unapplied {
        path: path.clone(),
        said: fair_base::Foreign::new(why),
    })))
}

/// Whether a file at one of the paths leaves no room for one at the other: they are one path, or one is a folder of the other.
fn in_one_place(a: &RepoPath, b: &RepoPath) -> bool {
    let holds = |above: &RepoPath, path: &RepoPath| {
        (path.as_str().strip_prefix(above.as_str()))
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    };
    holds(a, b) || holds(b, a)
}

impl Git {
    /// The tree `base` with a person's git patch `patch` applied, each file's hunks by `diffy`. As `git apply` does, it refuses a patch that reads a file which is not there, or that makes a file where one is that the patch does not take away.
    ///
    /// # Errors
    /// When the patch does not read or apply, or when the store does not hold `base`.
    pub fn apply_patch(&self, base: &TreeId, patch: &Patch) -> Result<TreeId, GitError> {
        let repo = self.local_writing()?;
        let mut files = crate::objects::files_under(&repo, base, &RepoDir::TOP)?;
        let mut changes = Diff::new();
        let patched: Vec<PatchedFile<'_>> = patched_files(&patch.0)
            .collect::<Result<_, _>>()
            .map_err(|fault| GitError(Cause::PatchRefused(fault)))?;
        // The files whose place an earlier part of the patch took, for the later part that takes each away.
        let mut displaced: BTreeMap<RepoPath, TreeFile> = BTreeMap::new();
        for (at, file) in patched.iter().enumerate() {
            let held = match &file.read {
                Some(name) => {
                    let held = displaced.get(name).or_else(|| files.get(name));
                    Some(held.cloned().ok_or_else(|| {
                        unapplied(
                            name,
                            std::io::Error::new(
                                std::io::ErrorKind::NotFound,
                                "the patch reads this file, and it is not there",
                            ),
                        )
                    })?)
                }
                None => None,
            };
            let before = match &held {
                Some(held) => crate::objects::find_blob(&repo, &held.blob)?.data.clone(),
                None => Vec::new(),
            };
            if let Some(path) = file.read.as_ref().filter(|_| file.gone) {
                if file.write.is_none() {
                    file.applied(&before, path)?;
                }
                if displaced.remove(path).is_none() {
                    files.remove(path);
                    changes.insert(path.clone(), None);
                }
            }
            if let Some(write) = &file.write {
                let there: Vec<RepoPath> = (files.keys())
                    .filter(|held| in_one_place(held, write))
                    .cloned()
                    .collect();
                for path in there {
                    if !patched.iter().skip(at + 1).any(|later| later.frees(&path)) {
                        return Err(unapplied(
                            write,
                            std::io::Error::new(
                                std::io::ErrorKind::AlreadyExists,
                                "the patch makes this file, and one is there",
                            ),
                        ));
                    }
                    if let Some(held) = files.remove(&path) {
                        changes.insert(path.clone(), None);
                        displaced.insert(path, held);
                    }
                }
                let after = file.applied(&before, write)?;
                let id = repo.write_blob(after).map_err(failed("write a blob"))?;
                let blob: BlobId = our_id(&id);
                let mode = (file.mode)
                    .or(held.map(|held| held.mode))
                    .unwrap_or(FileMode::File);
                let entry = TreeFile { mode, blob };
                files.insert(write.clone(), entry.clone());
                changes.insert(write.clone(), Some(entry));
            }
        }
        write_tree(&repo, Some(&gix_id(base)), &changes)
    }
}
