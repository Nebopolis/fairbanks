//! Ref names and steps, path rules and revisions, each checked once where it
//! is made.

use std::borrow::Cow;

use fair_base::{
    BranchName, Cell, NamedPath, Numbered, Oid, RepoDir, RepoEntry, RepoPath, ShortHash,
};

use crate::{
    Defaults, DiffText, EnvMark, FileEnding, Identity, MarkerLabel, PathRule, RefName, RefStep,
    ReflogReason, Rev,
};

/// Where git keeps the remote-tracking branches.
const REMOTES: RefName = fair_base::fixed!(RefName, "refs/remotes");

/// Whether git would take `text` as a full ref name.
fn is_ref(text: &str) -> bool {
    todo!()
}

/// The ref `text` names, refused when git would refuse it.
/// Git spells a ref's name, which this crate reads with `Spelt`.
impl fair_form::Spells for RefName {}

impl std::str::FromStr for RefName {
    type Err = fair_base::Unparsed;

    fn from_str(text: &str) -> Result<RefName, fair_base::Unparsed> {
        todo!()
    }
}

/// Its text.
impl std::fmt::Display for RefName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        todo!()
    }
}

impl RefName {
    /// A ref the program writes as a literal: `refs/`, then literal steps,
    /// built at compile time through [`fair_base::fixed!`].
    #[doc(hidden)]
    #[must_use]
    pub const fn __fixed(text: &'static str) -> RefName {
        todo!()
    }

    /// The local ref of `branch`.
    #[must_use]
    pub fn branch(branch: &BranchName) -> RefName {
        todo!()
    }

    /// The directory of every remote's copies of its branches.
    fn remotes() -> RefName {
        todo!()
    }

    /// The ref of the remote `remote`'s copy of `branch`, `refs/remotes/<remote>/<branch>`; none where git would refuse it.
    pub(crate) fn remote(remote: &str, branch: &BranchName) -> Option<RefName> {
        todo!()
    }

    /// The branch whose copy of the remote `remote` it is, as [`RefName::remote`] names it.
    pub(crate) fn remote_branch(&self, remote: &str) -> Option<BranchName> {
        todo!()
    }

    /// The text of its name below the directory `dir`; `None` when `dir` does not hold it.
    fn below(&self, dir: &RefName) -> Option<&str> {
        todo!()
    }

    /// This ref as a directory, with `step` as its last step.
    #[must_use]
    pub fn join(&self, step: &RefStep) -> RefName {
        todo!()
    }

    /// The branch it names, when it is a local branch's ref.
    pub(crate) fn branch_name(&self) -> Option<BranchName> {
        todo!()
    }

    /// Its steps below the directory `dir`, the first one first; `None` when `dir` does not hold it, or when one of them is a step git refuses at a name's end, such as `a.`, which no caller could join.
    pub(crate) fn steps_under(&self, dir: &RefName) -> Option<Vec<RefStep>> {
        todo!()
    }
}

/// Whether `text` is one step git takes between two slashes.
fn is_step(text: &str) -> bool {
    todo!()
}

/// The step `text` spells, refused when it holds a slash or git would refuse it between two slashes.
impl std::str::FromStr for RefStep {
    type Err = fair_base::Unparsed;

    fn from_str(text: &str) -> Result<RefStep, fair_base::Unparsed> {
        todo!()
    }
}

/// Its text.
impl std::fmt::Display for RefStep {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        todo!()
    }
}

impl RefStep {
    /// The step of a numbered id, its word: its prefix of letters and its number's digits, which the derive alone writes, so it is always one step.
    #[must_use]
    pub fn numbered<T: Numbered>(id: &T) -> RefStep {
        todo!()
    }

    /// A step the program writes as a literal: lower-case letters, digits,
    /// `-` and `_`, built at compile time through [`fair_base::fixed!`].
    #[doc(hidden)]
    #[must_use]
    pub const fn __fixed(text: &'static str) -> RefStep {
        todo!()
    }
}

/// An object's hex digits are always one step.
impl<K> From<&Oid<K>> for RefStep {
    fn from(oid: &Oid<K>) -> RefStep {
        todo!()
    }
}

/// A short hash's eight hex digits are always one step.
impl From<ShortHash> for RefStep {
    fn from(hash: ShortHash) -> RefStep {
        todo!()
    }
}

/// A number's digits are always one step.
impl From<u64> for RefStep {
    fn from(number: u64) -> RefStep {
        todo!()
    }
}

/// What a path rule names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Rule {
    /// One file.
    File(RepoPath),
    /// A folder with all it holds.
    Dir(RepoDir),
    /// A file or a folder with all it holds, whichever lies at the path.
    Named(NamedPath),
    /// Every file whose name ends with the literal, in any folder.
    Ending(&'static str),
}

/// Whether `text` may end a file's name in a rule: not empty, and no slash or glob character.
const fn is_ending(text: &str) -> bool {
    todo!()
}

impl PathRule {
    /// The file at `path`.
    #[must_use]
    pub fn file(path: RepoPath) -> PathRule {
        todo!()
    }

    /// The folder `dir`, with all it holds.
    #[must_use]
    pub fn dir(dir: RepoDir) -> PathRule {
        todo!()
    }

    /// The file `entry` is, or the folder with all it holds.
    #[must_use]
    pub fn entry(entry: RepoEntry) -> PathRule {
        todo!()
    }

    /// Whatever lies at `path`, a file or a folder with all it holds.
    #[must_use]
    pub fn named(path: NamedPath) -> PathRule {
        todo!()
    }

    /// Every file whose name ends with `ending`, in any folder.
    #[must_use]
    pub const fn ending(ending: FileEnding) -> PathRule {
        todo!()
    }

    /// Whether it names `path`.
    #[must_use]
    pub fn holds(&self, path: &RepoPath) -> bool {
        todo!()
    }

    /// The text of the path it names, a file's or a folder's, or the literal that ends a file's name.
    fn text(&self) -> &str {
        todo!()
    }

    /// The pathspec gix reads it as, from a checkout's top, whatever magic a person's environment sets.
    pub(crate) fn pathspec(&self) -> String {
        todo!()
    }

    /// The line of the local exclude file that hides it, each character a pattern reads as more than itself escaped.
    pub(crate) fn exclude_line(&self) -> String {
        todo!()
    }
}

/// The revision `text` spells, refused when it is empty, holds a NUL or a line break, or starts with a dash.
impl std::str::FromStr for Rev {
    type Err = fair_base::Unparsed;

    fn from_str(text: &str) -> Result<Rev, fair_base::Unparsed> {
        todo!()
    }
}

/// A revision's word is its text.
impl fair_base::Word for Rev {
    fn word(&self) -> impl std::fmt::Display + '_ {
        todo!()
    }
}

impl crate::Head {
    /// The commit it is at.
    ///
    /// # Errors
    /// Before the first commit, when no commit has the name HEAD.
    pub fn committed(self) -> Result<fair_base::CommitId, crate::GitError> {
        todo!()
    }
}

impl Defaults {
    /// Whether `branch` is a default branch.
    #[must_use]
    pub fn holds(&self, branch: &BranchName) -> bool {
        todo!()
    }

    /// The names, in order.
    #[must_use]
    pub fn names(&self) -> &[BranchName] {
        todo!()
    }
}

/// Whether `text` is a valid environment variable name: non-empty ASCII printable without `=`, NUL, or whitespace.
const fn is_env_mark(text: &str) -> bool {
    todo!()
}

impl EnvMark {
    /// A fixed environment variable name built at compile time through [`fair_base::fixed!`].
    #[doc(hidden)]
    #[must_use]
    pub const fn __fixed(text: &'static str) -> EnvMark {
        todo!()
    }
}

impl std::fmt::Display for EnvMark {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        todo!()
    }
}

/// Whether `text` is a valid single-line reflog reason: non-empty with no line break or NUL.
const fn is_reflog_reason(text: &str) -> bool {
    todo!()
}

impl ReflogReason {
    /// A fixed reflog reason built at compile time through [`fair_base::fixed!`].
    #[doc(hidden)]
    #[must_use]
    pub const fn __fixed(text: &'static str) -> ReflogReason {
        todo!()
    }
}

/// Whether `text` is a valid conflict marker label: non-empty, no line break, tab, or NUL, and no leading or trailing space.
const fn is_marker_label(text: &str) -> bool {
    todo!()
}

impl MarkerLabel {
    /// A fixed conflict marker label built at compile time through [`fair_base::fixed!`].
    #[doc(hidden)]
    #[must_use]
    pub const fn __fixed(text: &'static str) -> MarkerLabel {
        todo!()
    }
}

impl std::fmt::Display for MarkerLabel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        todo!()
    }
}

impl TryFrom<MarkerLabel> for Cell {
    type Error = fair_base::Unparsed;

    fn try_from(label: MarkerLabel) -> Result<Cell, fair_base::Unparsed> {
        todo!()
    }
}

impl FileEnding {
    /// A fixed file-name ending built at compile time through [`fair_base::fixed!`].
    #[doc(hidden)]
    #[must_use]
    pub const fn __fixed(text: &'static str) -> FileEnding {
        todo!()
    }
}

/// Whether `bytes` is a valid git signature field (name or email): non-empty, no `<`, `>`, line break, or NUL, and no leading or trailing space.
const fn is_actor_part(bytes: &[u8]) -> bool {
    todo!()
}

impl Identity {
    /// A fixed git commit identity `"Name <email>"` built at compile time through [`fair_base::fixed!`].
    #[doc(hidden)]
    #[must_use]
    pub const fn __fixed(text: &'static str) -> Identity {
        todo!()
    }
}

impl std::fmt::Display for DiffText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        todo!()
    }
}

fair_base::typed_text!(DiffText);
