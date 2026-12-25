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
    text.starts_with("refs/") && gix::validate::reference::name(text.into()).is_ok()
}

/// The ref `text` names, refused when git would refuse it.
/// Git spells a ref's name, which this crate reads with `Spelt`.
impl fair_form::Spells for RefName {}

impl std::str::FromStr for RefName {
    type Err = fair_base::Unparsed;

    fn from_str(text: &str) -> Result<RefName, fair_base::Unparsed> {
        is_ref(text)
            .then(|| RefName(text.to_owned().into()))
            .ok_or_else(|| fair_base::Unparsed::new("ref", text))
    }
}

/// Its text.
impl std::fmt::Display for RefName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl RefName {
    /// A ref the program writes as a literal: `refs/`, then literal steps,
    /// built at compile time through [`fair_base::fixed!`].
    #[doc(hidden)]
    #[must_use]
    pub const fn __fixed(text: &'static str) -> RefName {
        assert!(
            matches!(text.as_bytes(), [b'r', b'e', b'f', b's', b'/', ..])
                && matches!(fair_base::literal_steps(text), Some(2..)),
            "a fixed ref is `refs/`, then steps of lower-case letters, digits, `-` and `_`"
        );
        RefName(Cow::Borrowed(text))
    }

    /// The local ref of `branch`.
    #[must_use]
    pub fn branch(branch: &BranchName) -> RefName {
        RefName(branch.full_ref().into())
    }

    /// The directory of every remote's copies of its branches.
    fn remotes() -> RefName {
        REMOTES
    }

    /// The ref of the remote `remote`'s copy of `branch`, `refs/remotes/<remote>/<branch>`; none where git would refuse it.
    pub(crate) fn remote(remote: &str, branch: &BranchName) -> Option<RefName> {
        let dir = RefName::remotes().join(&remote.parse().ok()?);
        format!("{dir}/{branch}").parse().ok()
    }

    /// The branch whose copy of the remote `remote` it is, as [`RefName::remote`] names it.
    pub(crate) fn remote_branch(&self, remote: &str) -> Option<BranchName> {
        let dir = RefName::remotes().join(&remote.parse().ok()?);
        self.below(&dir)?.parse().ok()
    }

    /// The text of its name below the directory `dir`; `None` when `dir` does not hold it.
    fn below(&self, dir: &RefName) -> Option<&str> {
        self.0.strip_prefix(dir.0.as_ref())?.strip_prefix('/')
    }

    /// This ref as a directory, with `step` as its last step.
    #[must_use]
    pub fn join(&self, step: &RefStep) -> RefName {
        RefName(format!("{}/{}", self.0, step.0).into())
    }

    /// The branch it names, when it is a local branch's ref.
    pub(crate) fn branch_name(&self) -> Option<BranchName> {
        BranchName::of_ref(&self.0)
    }

    /// Its steps below the directory `dir`, the first one first; `None` when `dir` does not hold it, or when one of them is a step git refuses at a name's end, such as `a.`, which no caller could join.
    pub(crate) fn steps_under(&self, dir: &RefName) -> Option<Vec<RefStep>> {
        (self.below(dir)?.split('/'))
            .map(|step| step.parse().ok())
            .collect()
    }
}

/// Whether `text` is one step git takes between two slashes.
fn is_step(text: &str) -> bool {
    !text.is_empty() && !text.contains('/') && is_ref(&format!("refs/{text}"))
}

/// The step `text` spells, refused when it holds a slash or git would refuse it between two slashes.
impl std::str::FromStr for RefStep {
    type Err = fair_base::Unparsed;

    fn from_str(text: &str) -> Result<RefStep, fair_base::Unparsed> {
        is_step(text)
            .then(|| RefStep(text.to_owned().into()))
            .ok_or_else(|| fair_base::Unparsed::new("ref's step", text))
    }
}

/// Its text.
impl std::fmt::Display for RefStep {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl RefStep {
    /// The step of a numbered id, its word: its prefix of letters and its number's digits, which the derive alone writes, so it is always one step.
    #[must_use]
    pub fn numbered<T: Numbered>(id: &T) -> RefStep {
        RefStep(id.word().to_string().into())
    }

    /// A step the program writes as a literal: lower-case letters, digits,
    /// `-` and `_`, built at compile time through [`fair_base::fixed!`].
    #[doc(hidden)]
    #[must_use]
    pub const fn __fixed(text: &'static str) -> RefStep {
        assert!(
            matches!(fair_base::literal_steps(text), Some(1)),
            "a fixed ref step is lower-case letters, digits, `-` and `_`"
        );
        RefStep(Cow::Borrowed(text))
    }
}

/// An object's hex digits are always one step.
impl<K> From<&Oid<K>> for RefStep {
    fn from(oid: &Oid<K>) -> RefStep {
        RefStep(oid.to_string().into())
    }
}

/// A short hash's eight hex digits are always one step.
impl From<ShortHash> for RefStep {
    fn from(hash: ShortHash) -> RefStep {
        RefStep(hash.to_string().into())
    }
}

/// A number's digits are always one step.
impl From<u64> for RefStep {
    fn from(number: u64) -> RefStep {
        RefStep(number.to_string().into())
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
    let bytes = text.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        if matches!(bytes[at], b'/' | b'*' | b'?' | b'[' | b']' | b'\\' | b'!') {
            return false;
        }
        at += 1;
    }
    !bytes.is_empty()
}

impl PathRule {
    /// The file at `path`.
    #[must_use]
    pub fn file(path: RepoPath) -> PathRule {
        PathRule(Rule::File(path))
    }

    /// The folder `dir`, with all it holds.
    #[must_use]
    pub fn dir(dir: RepoDir) -> PathRule {
        PathRule(Rule::Dir(dir))
    }

    /// The file `entry` is, or the folder with all it holds.
    #[must_use]
    pub fn entry(entry: RepoEntry) -> PathRule {
        PathRule(match entry {
            RepoEntry::File(file) => Rule::File(file),
            RepoEntry::Dir(dir) => Rule::Dir(dir),
        })
    }

    /// Whatever lies at `path`, a file or a folder with all it holds.
    #[must_use]
    pub fn named(path: NamedPath) -> PathRule {
        PathRule(Rule::Named(path))
    }

    /// Every file whose name ends with `ending`, in any folder.
    #[must_use]
    pub const fn ending(ending: FileEnding) -> PathRule {
        PathRule(Rule::Ending(ending.0))
    }

    /// Whether it names `path`.
    #[must_use]
    pub fn holds(&self, path: &RepoPath) -> bool {
        match &self.0 {
            Rule::File(file) => path == file,
            Rule::Dir(dir) => dir.holds(path).is_some(),
            Rule::Named(at) => at.covers(path),
            Rule::Ending(text) => path.file_name().ends_with(text),
        }
    }

    /// The text of the path it names, a file's or a folder's, or the literal that ends a file's name.
    fn text(&self) -> &str {
        match &self.0 {
            Rule::File(path) => path.as_str(),
            Rule::Named(path) => path.as_str(),
            Rule::Dir(dir) => dir.path_text(),
            Rule::Ending(text) => text,
        }
    }

    /// The pathspec gix reads it as, from a checkout's top, whatever magic a person's environment sets.
    pub(crate) fn pathspec(&self) -> String {
        match &self.0 {
            Rule::File(_) | Rule::Dir(_) | Rule::Named(_) => {
                format!(":(top,literal){}", self.text())
            }
            Rule::Ending(text) => format!(":(top,glob)**/*{text}"),
        }
    }

    /// The line of the local exclude file that hides it, each character a pattern reads as more than itself escaped.
    pub(crate) fn exclude_line(&self) -> String {
        let text = self.text();
        let mut line = String::from(match self.0 {
            Rule::File(_) | Rule::Dir(_) | Rule::Named(_) => "/",
            Rule::Ending(_) => "*",
        });
        for c in text.chars() {
            if matches!(c, '*' | '?' | '[' | '\\') {
                line.push('\\');
            }
            line.push(c);
        }
        if line.ends_with(' ') {
            line.insert(line.len() - 1, '\\');
        }
        line
    }
}

/// The revision `text` spells, refused when it is empty, holds a NUL or a line break, or starts with a dash.
impl std::str::FromStr for Rev {
    type Err = fair_base::Unparsed;

    fn from_str(text: &str) -> Result<Rev, fair_base::Unparsed> {
        let one = !text.is_empty() && !text.starts_with('-') && !text.contains(['\0', '\n', '\r']);
        one.then(|| Rev(text.to_owned()))
            .ok_or_else(|| fair_base::Unparsed::new("revision", text))
    }
}

/// A revision's word is its text.
impl fair_base::Word for Rev {
    fn word(&self) -> impl std::fmt::Display + '_ {
        &*self.0
    }
}

impl crate::Head {
    /// The commit it is at.
    ///
    /// # Errors
    /// Before the first commit, when no commit has the name HEAD.
    pub fn committed(self) -> Result<fair_base::CommitId, crate::GitError> {
        self.commit.ok_or_else(|| {
            crate::GitError(crate::Cause::NoCommit {
                rev: Rev("HEAD".to_owned()),
            })
        })
    }
}

impl Defaults {
    /// Whether `branch` is a default branch.
    #[must_use]
    pub fn holds(&self, branch: &BranchName) -> bool {
        self.names.contains(branch)
    }

    /// The names, in order.
    #[must_use]
    pub fn names(&self) -> &[BranchName] {
        &self.names
    }
}

/// Whether `text` is a valid environment variable name: non-empty ASCII printable without `=`, NUL, or whitespace.
const fn is_env_mark(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.is_empty() {
        return false;
    }
    let mut at = 0;
    while at < bytes.len() {
        let byte = bytes[at];
        if !byte.is_ascii_graphic() || byte == b'=' {
            return false;
        }
        at += 1;
    }
    true
}

impl EnvMark {
    /// A fixed environment variable name built at compile time through [`fair_base::fixed!`].
    #[doc(hidden)]
    #[must_use]
    pub const fn __fixed(text: &'static str) -> EnvMark {
        assert!(
            is_env_mark(text),
            "an environment mark is non-empty ASCII without `=` or whitespace"
        );
        EnvMark(text)
    }
}

impl std::fmt::Display for EnvMark {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

/// Whether `text` is a valid single-line reflog reason: non-empty with no line break or NUL.
const fn is_reflog_reason(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.is_empty() {
        return false;
    }
    let mut at = 0;
    while at < bytes.len() {
        if matches!(bytes[at], b'\n' | b'\r' | 0) {
            return false;
        }
        at += 1;
    }
    true
}

impl ReflogReason {
    /// A fixed reflog reason built at compile time through [`fair_base::fixed!`].
    #[doc(hidden)]
    #[must_use]
    pub const fn __fixed(text: &'static str) -> ReflogReason {
        assert!(
            is_reflog_reason(text),
            "a reflog reason is non-empty and holds no line break or NUL"
        );
        ReflogReason(text)
    }
}

/// Whether `text` is a valid conflict marker label: non-empty, no line break, tab, or NUL, and no leading or trailing space.
const fn is_marker_label(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.is_empty() || bytes[0] == b' ' || bytes[bytes.len() - 1] == b' ' {
        return false;
    }
    let mut at = 0;
    while at < bytes.len() {
        if matches!(bytes[at], b'\n' | b'\r' | b'\t' | 0) {
            return false;
        }
        at += 1;
    }
    true
}

impl MarkerLabel {
    /// A fixed conflict marker label built at compile time through [`fair_base::fixed!`].
    #[doc(hidden)]
    #[must_use]
    pub const fn __fixed(text: &'static str) -> MarkerLabel {
        assert!(
            is_marker_label(text),
            "a marker label is non-empty, single-line, tab-free, and trimmed"
        );
        MarkerLabel(text)
    }
}

impl std::fmt::Display for MarkerLabel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl TryFrom<MarkerLabel> for Cell {
    type Error = fair_base::Unparsed;

    fn try_from(label: MarkerLabel) -> Result<Cell, fair_base::Unparsed> {
        label.0.parse()
    }
}

impl FileEnding {
    /// A fixed file-name ending built at compile time through [`fair_base::fixed!`].
    #[doc(hidden)]
    #[must_use]
    pub const fn __fixed(text: &'static str) -> FileEnding {
        assert!(
            is_ending(text),
            "a rule's ending holds no slash or glob character"
        );
        FileEnding(text)
    }
}

/// Whether `bytes` is a valid git signature field (name or email): non-empty, no `<`, `>`, line break, or NUL, and no leading or trailing space.
const fn is_actor_part(bytes: &[u8]) -> bool {
    if bytes.is_empty() || bytes[0] == b' ' || bytes[bytes.len() - 1] == b' ' {
        return false;
    }
    let mut at = 0;
    while at < bytes.len() {
        if matches!(bytes[at], b'<' | b'>' | b'\n' | b'\r' | 0) {
            return false;
        }
        at += 1;
    }
    true
}

impl Identity {
    /// A fixed git commit identity `"Name <email>"` built at compile time through [`fair_base::fixed!`].
    #[doc(hidden)]
    #[must_use]
    pub const fn __fixed(text: &'static str) -> Identity {
        let bytes = text.as_bytes();
        let mut open = 0;
        let mut found = false;
        let mut at = 0;
        while at < bytes.len() {
            if bytes[at] == b'<' {
                open = at;
                found = true;
                break;
            }
            at += 1;
        }
        assert!(
            found
                && open >= 2
                && bytes[open - 1] == b' '
                && bytes[bytes.len() - 1] == b'>'
                && open + 1 < bytes.len() - 1,
            "a fixed identity is `Name <email>`"
        );
        let (head, rest) = text.split_at(open);
        let (name, _) = head.split_at(open - 1);
        let (_, email_with_close) = rest.split_at(1);
        let (email, _) = email_with_close.split_at(email_with_close.len() - 1);
        assert!(
            is_actor_part(name.as_bytes()) && is_actor_part(email.as_bytes()),
            "an identity's name and email hold no `<`, `>`, line break, or NUL"
        );
        Identity { name, email }
    }
}

impl std::fmt::Display for DiffText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

fair_base::typed_text!(DiffText);
