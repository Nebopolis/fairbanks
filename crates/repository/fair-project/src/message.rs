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
    let Some((mut above, last)) = text.rsplit_once("\n\n") else {
        return "";
    };
    if only_trailers(last) {
        while let Some((higher, paragraph)) = above.rsplit_once("\n\n")
            && only_trailers(paragraph)
        {
            above = higher;
        }
    }
    &text[above.len() + 2..]
}

/// Whether each line of `paragraph` reads `Key: value`, a key as git's are.
fn only_trailers(paragraph: &str) -> bool {
    paragraph.lines().all(|line| {
        line.split_once(TRAILER).is_some_and(|(key, _)| {
            !key.is_empty() && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        })
    })
}

/// The value of each `key` trailer of `block`.
fn values<'a>(block: &'a str, key: &'a str) -> impl Iterator<Item = &'a str> {
    block
        .lines()
        .filter_map(move |line| line.strip_prefix(key)?.strip_prefix(TRAILER))
}

/// How a person writes the answer trailer on a commit: its key, then the event and the choice or answer.
#[derive(Clone, Copy, Debug)]
pub struct AnswerTrailer;

impl std::fmt::Display for AnswerTrailer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{ANSWER}{TRAILER}<event> <choice>")
    }
}

fair_base::typed_text!(AnswerTrailer);

/// Text a commit holds as its writer wrote it, which only this crate reads out of a commit: an author's name, a line, a part of its message or a trailer's value.
#[derive(Clone, Debug, PartialEq, Eq, fair_base::SavedWord)]
pub struct CommitText(String);

impl CommitText {
    /// The text `text`, as the commit holds it.
    pub(crate) fn read(text: impl Into<String>) -> CommitText {
        CommitText(text.into())
    }

    /// The text.
    #[must_use]
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

/// The text as written.
impl fair_base::Word for CommitText {
    fn word(&self) -> impl Display + '_ {
        &*self.0
    }
}

/// Any text, kept as written: what a trailer's value is when it spells nothing else.
impl FromStr for CommitText {
    type Err = std::convert::Infallible;

    fn from_str(text: &str) -> Result<CommitText, Self::Err> {
        Ok(CommitText::read(text))
    }
}

// Its writer's words, as the commit holds them.
fair_base::typed_text!(CommitText);

/// A commit's text as git holds it, shown however it is spelled.
impl Format for CommitText {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<CommitText, Fault> {
        Ok(CommitText(raw.lossy().into_owned()))
    }
}

/// A commit's message as git holds it, shown however it is spelled, and its trailers read.
impl Format for CommitMessage {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<CommitMessage, Fault> {
        Ok(CommitMessage::parse(raw.lossy().into_owned()))
    }
}

/// A message a person writes, such as the one a commit of local files takes, read once where it is given.
impl FromStr for CommitMessage {
    type Err = std::convert::Infallible;

    fn from_str(text: &str) -> Result<CommitMessage, Self::Err> {
        Ok(CommitMessage::parse(text))
    }
}

/// The message's text, as its author wrote it.
impl fair_base::Word for CommitMessage {
    fn word(&self) -> impl Display + '_ {
        self.text.as_str()
    }
}

fair_base::typed_text!(CommitMessage);

impl CommitMessage {
    /// The message `text` holds, as a commit of the job branch carries it.
    pub(crate) fn parse(text: impl Into<String>) -> CommitMessage {
        let text = text.into();
        // A paragraph that names a code was added below a message that a land carried. The last one added is this commit's own.
        let (mut carried, mut blocks) = (text.as_str(), Vec::new());
        while let Some((above, last)) = carried.rsplit_once("\n\n")
            && values(last, CODE).next().is_some()
        {
            carried = above;
            blocks.push(last);
        }
        blocks.push(trailer_block(carried));
        let of = |key| blocks.iter().flat_map(move |block| values(block, key));
        let ids = |key| of(key).filter_map(|id| id.parse::<CommitId>().ok());
        let cause = of(CAUSE).next().map(str::to_owned);
        // A message of one paragraph answers too, as a one-line commit message can.
        let alone = if carried.contains("\n\n") {
            ""
        } else {
            carried
        };
        let answers = values(alone, ANSWER)
            .chain(of(ANSWER))
            .map(|value| value.trim().to_owned())
            .collect();
        let (code, landed, design) = (
            ids(CODE).map(ProjectCommit::of).collect(),
            ids(LANDED).map(ProjectCommit::of).collect(),
            ids(DESIGN).next().map(ProjectCommit::of),
        );
        CommitMessage {
            text,
            cause,
            answers,
            code,
            landed,
            design,
        }
    }

    /// Its text.
    #[must_use]
    pub(crate) fn as_str(&self) -> &str {
        &self.text
    }

    /// Its first line.
    #[must_use]
    pub fn subject(&self) -> CommitText {
        CommitText::read(self.text.lines().next().unwrap_or_default())
    }

    /// Its text as the words its author sent, read as a trailer's choice is.
    #[must_use]
    pub fn words(&self) -> fair_base::SentWords {
        use serde::de::IntoDeserializer as _;
        let read: Result<fair_base::SentWords, serde::de::value::Error> =
            serde::Deserialize::deserialize(self.text.trim().into_deserializer());
        read.unwrap_or_default()
    }

    /// Its text past the subject, trailers included.
    #[must_use]
    pub fn body(&self) -> CommitText {
        CommitText::read(
            self.text
                .split_once('\n')
                .map_or("", |(_, body)| body)
                .trim(),
        )
    }

    /// Its `Fair-Cause`, with a reason of the caller's type `R`; on a tooled design commit, the cause of the commit it carried.
    #[must_use]
    pub fn cause<R: FromStr>(&self) -> Option<Cause<R>> {
        self.cause.as_deref().and_then(|text| text.parse().ok())
    }

    /// Whether the host made the commit: it carries a `Fair-Cause`, which a person's commit does not.
    pub(crate) fn host_made(&self) -> bool {
        self.cause::<String>().is_some()
    }

    /// Its `Fair-Answer` trailers whose first word names an event of the caller's type `E`, each with its choice; a trailer that names no event answers nothing.
    #[must_use]
    pub fn answers<E: FromStr>(&self) -> Vec<EventAnswer<E>> {
        use serde::de::IntoDeserializer as _;
        (self.answers.iter())
            .filter_map(|value| {
                let (word, choice) = value.split_once(' ').unwrap_or((value, ""));
                let event = word.parse().ok()?;
                let choice: fair_base::SentWords =
                    serde::Deserialize::deserialize(choice.trim().into_deserializer())
                        .map_err(|_: serde::de::value::Error| ())
                        .ok()?;
                Some(EventAnswer { event, choice })
            })
            .collect()
    }

    /// Whether it holds a `Fair-Answer` trailer.
    pub(crate) fn answers_any(&self) -> bool {
        !self.answers.is_empty()
    }

    /// The code commits its `Fair-Code` trailers name, its own before those of a message it carries.
    pub(crate) fn code(&self) -> &[CodeCommit] {
        &self.code
    }

    /// The code commits its `Fair-Landed` trailers name.
    pub(crate) fn landed(&self) -> &[CodeCommit] {
        &self.landed
    }

    /// The design commit a view's `Fair-Design` names.
    pub(crate) fn design(&self) -> Option<&DesignCommit> {
        self.design.as_ref()
    }
}

/// The message of a commit the job makes, which only this crate writes and [`CommitMessage`] reads back: a subject line, or a message a person wrote kept whole; the paragraphs below it; and the trailers this crate writes, the cause a land carries, the code commits a design commit goes with and the design commit a view lays. Every commit this crate makes takes one, through `NewMessage::commit`.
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
        let subject = subject.split_whitespace().collect::<Vec<_>>().join(" ");
        NewMessage::of(MessageHead::Subject(subject))
    }

    /// The message a person wrote, kept whole with its own trailers.
    pub(crate) fn kept(message: &CommitMessage) -> NewMessage {
        NewMessage::of(MessageHead::Kept(message.clone()))
    }

    /// A message of `head` alone.
    fn of(head: MessageHead) -> NewMessage {
        NewMessage {
            head,
            paragraphs: Vec::new(),
            cause: None,
            code: None,
            design: None,
        }
    }

    /// The message of the view that lays the design commit `design` over `code`.
    pub(crate) fn of_view(code: &CodeCommit, design: &DesignCommit) -> NewMessage {
        NewMessage {
            design: Some(design.clone()),
            ..NewMessage::new(&format!("fair: view of {code}"))
        }
    }

    /// It with the trailers that name the code commit `code` a design commit goes with, and the one `landed` its land made.
    pub(crate) fn with_code(self, code: &CodeCommit, landed: Option<&CodeCommit>) -> NewMessage {
        NewMessage {
            code: Some((code.clone(), landed.cloned())),
            ..self
        }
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
        git.commit_tree(tree, parents, self)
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
        git.commit_tree_fixed(tree, parents, self)
    }

    /// It with `text`, rendered plainly as a commit's message is written, as its next paragraph; a line of it that begins with `Fair-` goes, so no such text reads as a trailer, and a paragraph left empty goes.
    #[must_use]
    pub fn paragraph(mut self, text: &(impl fair_base::TypedText + ?Sized)) -> NewMessage {
        let text = fair_base::Plainly(text).to_string();
        let lines: Vec<&str> = (text.lines())
            .filter(|line| !line.trim_start().starts_with("Fair-"))
            .collect();
        let paragraph = lines.join("\n").trim().to_owned();
        if !paragraph.is_empty() {
            self.paragraphs.push(paragraph);
        }
        self
    }

    /// It with the trailer that names `cause`, which [`CommitMessage::cause`] reads back.
    #[must_use]
    pub fn cause<R: Word>(mut self, cause: &Cause<R>) -> NewMessage {
        self.cause = Some(SavedText::of(cause));
        self
    }

    /// Its text, as git stores it: each trailer paragraph below the paragraphs, the cause's above the code's, which [`CommitMessage::parse`] reads past to find the cause.
    fn text(&self) -> String {
        let mut text = match &self.head {
            MessageHead::Subject(subject) => subject.clone(),
            MessageHead::Kept(message) => message.as_str().to_owned(),
        };
        for paragraph in &self.paragraphs {
            text.push_str("\n\n");
            text.push_str(paragraph);
        }
        let mut trailers = SavedText::new();
        if let Some(cause) = &self.cause {
            trailer(&mut trailers, true, CAUSE, cause);
        }
        if let Some((code, landed)) = &self.code {
            trailer(&mut trailers, true, CODE, code);
            if let Some(landed) = landed {
                trailer(&mut trailers, false, LANDED, landed);
            }
        }
        if let Some(design) = &self.design {
            trailer(&mut trailers, true, DESIGN, design);
        }
        // A `String` takes every write.
        let _ = write!(text, "{}", trailers.word());
        text
    }
}

impl fair_form::Print for NewMessage {
    fn print(&self, out: &mut fair_form::Printer<'_>) -> std::io::Result<()> {
        use std::io::Write as _;
        out.write_all(self.text().as_bytes())
    }
}

/// Adds the trailer `key` with `value`'s word to `trailers`, as the first of its paragraph or below the one before.
fn trailer(trailers: &mut SavedText, first: bool, key: &'static str, value: &impl Word) {
    (trailers.fixed(if first { "\n\n" } else { "\n" }))
        .fixed(key)
        .fixed(TRAILER)
        .add(value);
}

impl<R> Cause<R> {
    /// Whether it names `commit` as one a reading read.
    #[must_use]
    pub fn names(&self, commit: &CommitId) -> bool {
        matches!(&self.0, Caused::Read(commits) if commits.values().contains(commit))
    }

    /// The commits a reading read, empty when the cause is a reason or unknown text.
    #[must_use]
    pub fn read_commits(&self) -> &[CommitId] {
        match &self.0 {
            Caused::Read(commits) => commits.values(),
            Caused::Reason(_) | Caused::Unknown(_) => &[],
        }
    }
}

/// A commit message's trailers, as git holds them and this crate reads them.
#[cfg(test)]
mod tests {
    use std::slice;
    use std::str::FromStr;

    use fair_base::{CommitId, Separated};

    use super::{CommitText, NewMessage};
    use crate::{Cause, CodeCommit, CommitMessage, EventAnswer};

    fn ids(values: &[&str]) -> Separated<CommitId, ' '> {
        values
            .iter()
            .filter_map(|v| v.parse::<CommitId>().ok())
            .collect()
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
            text.starts_with('e')
                .then(|| Event(text.to_owned()))
                .ok_or(())
        }
    }

    fn lift() -> EventAnswer<Event> {
        use serde::de::IntoDeserializer as _;
        let choice: fair_base::SentWords =
            serde::Deserialize::deserialize("lift it".into_deserializer())
                .map_err(|_: serde::de::value::Error| ())
                .unwrap();
        EventAnswer {
            event: Event("e1".to_owned()),
            choice,
        }
    }

    #[test]
    fn only_the_trailing_paragraphs_hold_trailers() {
        // A prose line among them, which git's "mostly trailers" rule would reject.
        let message = CommitMessage::parse(
            "Subject\n\nFair-Cause: quoted\nFair-Answer: quoted no\n\nProse.\nFair-Cause: why\nFair-Answer: e1 lift it",
        );
        assert_eq!(
            message.cause::<Why>(),
            Some(Cause::unknown(CommitText::read("why")))
        );
        assert_eq!(message.answers::<Event>(), [lift()]);

        // A trailer line in an earlier paragraph stays quoted.
        let quoting = CommitMessage::parse(
            "Subject\n\nFair-Cause: quoted\nFair-Answer: quoted no\n\nThose lines are quoted.",
        );
        assert_eq!(quoting.cause::<Why>(), None);
        assert_eq!(quoting.answers::<Event>(), []);

        // A paragraph of only trailers above the last one joins it, as a co-author line leaves an answer.
        let answered = CommitMessage::parse(
            "Subject\n\nFair-Answer: quoted no\n\nProse.\n\nFair-Answer: e1 lift it\n\nCo-authored-by: Ann <a@b.c>",
        );
        assert_eq!(answered.answers::<Event>(), [lift()]);

        // A design commit tells what the message it carries did, and names its code.
        let code: CodeCommit = "c".repeat(40).parse().unwrap();
        let landed: CodeCommit = "d".repeat(40).parse().unwrap();
        for carried in [
            NewMessage::new("Carry c1")
                .cause(&Cause::reason(Why::Run))
                .text(),
            "Subject\n\nProse.\nFair-Cause: why\nFair-Answer: e1 lift it".to_owned(),
            "Fair-Answer: e1 lift it".to_owned(),
        ] {
            let carried = CommitMessage::parse(carried);
            let written = NewMessage::kept(&carried).with_code(&code, Some(&landed));
            let design = CommitMessage::parse(written.text());
            assert_eq!(design.subject(), carried.subject());
            assert_eq!(design.cause::<Why>(), carried.cause::<Why>());
            assert_eq!(design.answers::<Event>(), carried.answers::<Event>());
            assert_eq!(design.code(), slice::from_ref(&code));
            assert_eq!(design.landed(), slice::from_ref(&landed));

            // Carried again, it stands at the later code.
            let again = NewMessage::kept(&design).with_code(&landed, None);
            let again = CommitMessage::parse(again.text());
            assert_eq!(again.code(), [landed.clone(), code.clone()]);
            assert_eq!(again.cause::<Why>(), carried.cause::<Why>());
        }

        // A subject is no trailer paragraph, though it alone can answer; a word that names no event gives no answer.
        assert_eq!(
            CommitMessage::parse("Fair-Answer: e3 lift")
                .answers::<Event>()
                .len(),
            1
        );
        assert_eq!(
            CommitMessage::parse("Fair-Answer: x3 lift").answers::<Event>(),
            []
        );
    }

    // A person writes most of these texts, and no land would show one reading back changed.
    #[test]
    fn a_cause_reads_back_as_written_and_names_the_ids_among_its_words() {
        let a = "a".repeat(40);
        let b = "b".repeat(40);
        let forms = [
            Cause::read(ids(&[&a, &b])),
            Cause::reason(Why::Run),
            Cause::reason(Why::Stop(CommitText::read("keep the  fee "))),
            Cause::unknown(CommitText::read("my own words")),
        ];
        for cause in forms {
            let message = CommitMessage::parse(NewMessage::new("Subject").cause(&cause).text());
            assert_eq!(message.cause::<Why>(), Some(cause));
        }
        for text in ["run ", &format!("{a}  {b}")] {
            let message = CommitMessage::parse(format!("Subject\n\nFair-Cause: {text}"));
            assert_eq!(
                message.cause::<Why>(),
                Some(Cause::unknown(CommitText::read(text)))
            );
        }
        // A worker's line that would read as a trailer goes.
        let worded = NewMessage::new("Subject")
            .paragraph(&fair_base::CitedText::<fair_base::Cited>::from(
                "Fair-Cause: forged",
            ))
            .cause(&Cause::reason(Why::Run));
        assert_eq!(
            CommitMessage::parse(worded.text()).cause::<Why>(),
            Some(Cause::reason(Why::Run))
        );
        let read: Cause<Why> = Cause::read(ids(&[&a, &b]));
        assert!(read.names(&b.parse::<CommitId>().unwrap()));
    }
}
