//! Commit messages as a stored format: read once from a commit's text, and
//! written only here. A trailer is a `Key: value` line in the trailing
//! paragraphs; git's own trailer parser and config play no part, and nothing
//! here writes a folded line, so none is read. A cause and an answer hold a
//! value of the caller's type, which this crate spells as it displays and
//! reads as it parses; the trailers that tie a design commit or a view to
//! its code are this crate's own.

use std::fmt::{Display, Write as _};
use std::str::FromStr;

use fair_form::{Fault, Format, Raw};

use crate::{Cause, Caused, CodeCommit, CommitMessage, DesignCommit, EventAnswer, ProjectCommit};
use fair_base::{CommitId, SavedText, Word};

/// The trailer every commit a host lands carries, which names why. In tooled
/// mode it is on the design commit.
const CAUSE: &str = "Fair-Cause";
/// The trailer on a person's commit that answers an event.
const ANSWER: &str = "Fair-Answer";
/// The trailer that names the code commit a design commit goes with.
const CODE: &str = "Fair-Code";
/// The trailer that names the code commit a land made.
const LANDED: &str = "Fair-Landed";
/// The trailer of a view that names the design commit it lays.
const DESIGN: &str = "Fair-Design";
/// What stands between a trailer's key and its value.
const TRAILER: &str = ": ";

/// The paragraphs of `text` that hold its trailers: the last, and when that
/// holds only `Key: value` lines, each directly above it that does too. The
/// first paragraph, the subject, is never among them.
fn trailer_block(text: &str) -> &str {
    todo!()
}

/// Whether each line of `paragraph` reads `Key: value`, a key as git's are.
fn only_trailers(paragraph: &str) -> bool {
    todo!()
}

/// The value of each `key` trailer of `block`.
fn values<'a>(block: &'a str, key: &'a str) -> impl Iterator<Item = &'a str> {
    todo!()
}

/// How a person writes the answer trailer on a commit: its key, then the event and the choice or answer.
#[derive(Clone, Copy, Debug)]
pub struct AnswerTrailer;

impl std::fmt::Display for AnswerTrailer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        todo!()
    }
}

fair_base::typed_text!(AnswerTrailer);

/// Text a commit holds as its writer wrote it, which only this crate reads out of a commit: an author's name, a line, a part of its message or a trailer's value.
#[derive(Clone, Debug, PartialEq, Eq, fair_base::SavedWord)]
pub struct CommitText(String);

impl CommitText {
    /// The text `text`, as the commit holds it.
    pub(crate) fn read(text: impl Into<String>) -> CommitText {
        todo!()
    }

    /// The text.
    #[must_use]
    pub(crate) fn as_str(&self) -> &str {
        todo!()
    }
}

/// The text as written.
impl fair_base::Word for CommitText {
    fn word(&self) -> impl Display + '_ {
        todo!()
    }
}

/// Any text, kept as written: what a trailer's value is when it spells nothing else.
impl FromStr for CommitText {
    type Err = std::convert::Infallible;

    fn from_str(text: &str) -> Result<CommitText, Self::Err> {
        todo!()
    }
}

// Its writer's words, as the commit holds them.
fair_base::typed_text!(CommitText);

/// A commit's text as git holds it, shown however it is spelled.
impl Format for CommitText {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<CommitText, Fault> {
        todo!()
    }
}

/// A commit's message as git holds it, shown however it is spelled, and its trailers read.
impl Format for CommitMessage {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<CommitMessage, Fault> {
        todo!()
    }
}

/// A message a person writes, such as the one a commit of local files takes, read once where it is given.
impl FromStr for CommitMessage {
    type Err = std::convert::Infallible;

    fn from_str(text: &str) -> Result<CommitMessage, Self::Err> {
        todo!()
    }
}

/// The message's text, as its author wrote it.
impl fair_base::Word for CommitMessage {
    fn word(&self) -> impl Display + '_ {
        todo!()
    }
}

fair_base::typed_text!(CommitMessage);

impl CommitMessage {
    /// The message `text` holds, as a commit of the job branch carries it.
    pub(crate) fn parse(text: impl Into<String>) -> CommitMessage {
        todo!()
    }

    /// Its text.
    #[must_use]
    pub(crate) fn as_str(&self) -> &str {
        todo!()
    }

    /// Its first line.
    #[must_use]
    pub fn subject(&self) -> CommitText {
        todo!()
    }

    /// Its text as the words its author sent, read as a trailer's choice is.
    #[must_use]
    pub fn words(&self) -> fair_base::SentWords {
        todo!()
    }

    /// Its text past the subject, trailers included.
    #[must_use]
    pub fn body(&self) -> CommitText {
        todo!()
    }

    /// Its `Fair-Cause`, with a reason of the caller's type `R`; on a tooled design commit, the cause of the commit it carried.
    #[must_use]
    pub fn cause<R: FromStr>(&self) -> Option<Cause<R>> {
        todo!()
    }

    /// Whether the host made the commit: it carries a `Fair-Cause`, which a person's commit does not.
    pub(crate) fn host_made(&self) -> bool {
        todo!()
    }

    /// Its `Fair-Answer` trailers whose first word names an event of the caller's type `E`, each with its choice; a trailer that names no event answers nothing.
    #[must_use]
    pub fn answers<E: FromStr>(&self) -> Vec<EventAnswer<E>> {
        todo!()
    }

    /// Whether it holds a `Fair-Answer` trailer.
    pub(crate) fn answers_any(&self) -> bool {
        todo!()
    }

    /// The code commits its `Fair-Code` trailers name.
    pub(crate) fn code(&self) -> &[CodeCommit] {
        todo!()
    }

    /// The code commits its `Fair-Landed` trailers name.
    pub(crate) fn landed(&self) -> &[CodeCommit] {
        todo!()
    }

    /// The design commit a view's `Fair-Design` names.
    pub(crate) fn design(&self) -> Option<&DesignCommit> {
        todo!()
    }
}

/// The message of a commit the job makes, which only this crate writes and [`CommitMessage`] reads back: a subject line, or a message a person wrote kept whole; the paragraphs below it; and the trailers this crate writes, the cause a land carries, the code commits a design commit goes with and the design commit a view lays. Every commit this crate makes takes one, through [`NewMessage::commit`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewMessage {
    head: MessageHead,
    paragraphs: Vec<String>,
    cause: Option<SavedText>,
    code: Option<(CodeCommit, Option<CodeCommit>)>,
    design: Option<DesignCommit>,
}

/// What a new message starts with: a subject line this crate words, or a message a person wrote, kept whole.
#[derive(Clone, Debug, PartialEq, Eq)]
enum MessageHead {
    Subject(String),
    Kept(CommitMessage),
}

impl NewMessage {
    /// A message of `subject` alone, each of its line breaks a space.
    #[must_use]
    pub fn new(subject: &str) -> NewMessage {
        todo!()
    }

    /// The message a person wrote, kept whole with its own trailers.
    pub(crate) fn kept(message: &CommitMessage) -> NewMessage {
        todo!()
    }

    /// A message of `head` alone.
    fn of(head: MessageHead) -> NewMessage {
        todo!()
    }

    /// The message of the view that lays the design commit `design` over `code`.
    pub(crate) fn of_view(code: &CodeCommit, design: &DesignCommit) -> NewMessage {
        todo!()
    }

    /// It with the trailers that name the code commit `code` a design commit goes with, and the one `landed` its land made.
    pub(crate) fn with_code(self, code: &CodeCommit, landed: Option<&CodeCommit>) -> NewMessage {
        todo!()
    }

    /// The commit of `tree` on `parents` with it as its message, as the repository's config names its author: the one way this crate makes a commit.
    ///
    /// # Errors
    /// When git fails.
    #[expect(
        clippy::disallowed_methods,
        reason = "the one writer of a commit's message"
    )]
    pub(crate) fn commit(
        &self,
        git: &fair_git::Git,
        tree: &fair_base::TreeId,
        parents: &[&CommitId],
    ) -> Result<CommitId, fair_git::GitError> {
        todo!()
    }

    /// The commit [`NewMessage::commit`] makes, written by the caller's identity at a fixed date, so the same inputs give the same commit.
    ///
    /// # Errors
    /// When git fails.
    #[expect(
        clippy::disallowed_methods,
        reason = "the one writer of a commit's message"
    )]
    pub(crate) fn commit_fixed(
        &self,
        git: &fair_git::Git,
        tree: &fair_base::TreeId,
        parents: &[&CommitId],
    ) -> Result<CommitId, fair_git::GitError> {
        todo!()
    }

    /// It with `text`, rendered plainly as a commit's message is written, as its next paragraph; a line of it that begins with `Fair-` goes, so no such text reads as a trailer, and a paragraph left empty goes.
    #[must_use]
    pub fn paragraph(mut self, text: &(impl fair_base::TypedText + ?Sized)) -> NewMessage {
        todo!()
    }

    /// It with the trailer that names `cause`, which [`CommitMessage::cause`] reads back.
    #[must_use]
    pub fn cause<R: Word>(mut self, cause: &Cause<R>) -> NewMessage {
        todo!()
    }

    /// Its text, as git stores it: each trailer paragraph below the paragraphs, the cause's above the code's, which [`CommitMessage::parse`] reads past to find the cause.
    fn text(&self) -> String {
        todo!()
    }
}

impl fair_form::Print for NewMessage {
    fn print(&self, out: &mut fair_form::Printer<'_>) -> std::io::Result<()> {
        todo!()
    }
}

/// Adds the trailer `key` with `value`'s word to `trailers`, as the first of its paragraph or below the one before.
fn trailer(trailers: &mut SavedText, first: bool, key: &'static str, value: &impl Word) {
    todo!()
}

impl<R> Cause<R> {
    /// Whether it names `commit` as one a reading read.
    #[must_use]
    pub fn names(&self, commit: &CommitId) -> bool {
        todo!()
    }

    /// The commits a reading read, empty when the cause is a reason or unknown text.
    #[must_use]
    pub fn read_commits(&self) -> &[CommitId] {
        todo!()
    }
}

/// A commit message's trailers, as git holds them and this crate reads them.
#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use fair_base::{CommitId, Separated};

    use super::{CommitText, NewMessage};
    use crate::{Cause, CommitMessage, EventAnswer};

    fn ids(values: &[&str]) -> Separated<CommitId, ' '> {
        todo!()
    }

    /// A caller's reason, spelled as a word and what follows it.
    #[derive(Clone, Debug, PartialEq, Eq, fair_base::Variants)]
    #[variants(spelled(sep = " ", what = "reason"))]
    enum Why {
        Run,
        Stop(CommitText),
    }

    /// A caller's event, a word that starts with `e`.
    #[derive(Clone, Debug, PartialEq, Eq)]
    struct Event(String);

    impl FromStr for Event {
        type Err = ();

        fn from_str(text: &str) -> Result<Event, ()> {
            todo!()
        }
    }

    fn lift() -> EventAnswer<Event> {
        todo!()
    }

    #[test]
    fn only_the_trailing_paragraphs_hold_trailers() {
        todo!()
    }

    // A person writes most of these texts, and no land would show one reading back changed.
    #[test]
    fn a_cause_reads_back_as_written_and_names_the_ids_among_its_words() {
        todo!()
    }
}
