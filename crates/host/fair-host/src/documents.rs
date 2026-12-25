//! What a person reads of a job with no host, as the binary prints it:
//! `attention`, what waits on them; `why`, why a line reads as it does; and
//! what jobs no checkout has left behind. Each is a typed value of the
//! owners' types; its `Display` is the person's phrase. None crosses the
//! protocol.

use std::fmt;
use std::num::NonZeroUsize;

use fair_base::{CommitId, JobHash, Plainly, RepoPath, SaidFailure};
use fair_carry::{ChangeId, LandReason, Row, UnreadRow};
use fair_project::{AnswerTrailer, Blamed, CommitMessage};
use fair_protocol::events::Event;

use crate::error::StateUnread;

/// What waits on a person in a job with no host: the rows that need an edit on a concrete layer, the engine's open decisions and the host's open events, the other open rows, the change that holds the job from settling, and each ruling a later one reversed.
#[derive(Clone, Debug)]
#[expect(
    clippy::disallowed_types,
    reason = "a printed document of the engine's open decisions, which no state of the host's keeps"
)]
pub struct Attention {
    pub(crate) concrete: Vec<Row>,
    pub(crate) decisions: Vec<fair_carry::Decision>,
    pub(crate) open: Vec<Event>,
    pub(crate) other: Vec<Row>,
    pub(crate) holds: Option<ChangeId>,
    pub(crate) reversed: Vec<(Event, Event)>,
    pub(crate) unshown: Vec<Unshown>,
}

impl Attention {
    /// Whether everything that can wait on the person was read, so what it does not list does not wait.
    #[must_use]
    pub fn is_whole(&self) -> bool {
        self.unshown.is_empty()
    }
}

/// A part of the job that a document leaves out, since it does not read.
#[derive(Clone, Debug)]
pub(crate) enum Unshown {
    /// The job's saved state.
    State(StateUnread),
    /// The rows file at HEAD.
    Rows(SaidFailure<fair_lang::FindingCites>),
    /// One line of the rows file at HEAD.
    Row(UnreadRow),
}

/// Says what is left out and why, each part in a paragraph of its own.
fn write_unshown(f: &mut fmt::Formatter<'_>, unshown: &[Unshown]) -> fmt::Result {
    for part in unshown {
        match part {
            Unshown::State(why) => {
                f.write_str("The job's saved state does not read (")?;
                fmt::Display::fmt(&Plainly(why), f)?;
                f.write_str("), so nothing it holds is shown.\n\n")?;
            }
            Unshown::Rows(why) => {
                f.write_str("The findings file at HEAD does not read (")?;
                fmt::Display::fmt(&Plainly(why), f)?;
                f.write_str("), so none of its rows is shown.\n\n")?;
            }
            Unshown::Row(row) => {
                f.write_str(
                    "A line of the findings file at HEAD does not read, so it is not shown: ",
                )?;
                fmt::Display::fmt(row, f)?;
                f.write_str("\n\n")?;
            }
        }
    }
    Ok(())
}

/// Writes `text` into `f`, indenting every line after the first with two spaces.
fn write_indented(f: &mut fmt::Formatter<'_>, text: &str) -> fmt::Result {
    for (at, part) in text.split('\n').enumerate() {
        if at > 0 {
            f.write_str("\n  ")?;
        }
        f.write_str(part)?;
    }
    Ok(())
}

/// Writes one section heading and its items, each led by `- ` with later lines indented two spaces, when `items` is non-empty.
fn write_section<T>(
    f: &mut fmt::Formatter<'_>,
    heading: &str,
    items: &[T],
    mut item: impl FnMut(&T) -> String,
) -> fmt::Result {
    if items.is_empty() {
        return Ok(());
    }
    f.write_str(heading)?;
    f.write_str(":\n")?;
    for entry in items {
        f.write_str("- ")?;
        write_indented(f, &item(entry))?;
        f.write_str("\n")?;
    }
    f.write_str("\n")
}

/// One open row, as a person reads it.
fn format_row(row: &Row) -> String {
    let mut text = String::new();
    text.push_str(&row.id().to_string());
    text.push_str(" (");
    text.push_str(&row.kind().to_string());
    text.push_str(" at ");
    text.push_str(&row.at().to_string());
    text.push_str("): ");
    text.push_str(&Plainly(row.text()).to_string());
    let suggested = Plainly(row.suggested()).to_string();
    if !suggested.is_empty() {
        text.push_str(" [suggested: ");
        text.push_str(&suggested);
        text.push(']');
    }
    text
}

/// A reversed decision pair, the later then the earlier on its own line.
fn format_reversed((later, earlier): &(Event, Event)) -> String {
    let mut text = Plainly(later).to_string();
    text.push('\n');
    text.push_str(&Plainly(earlier).to_string());
    text
}

/// What waits on the person, in their words: each section's heading and its items, each decision as the engine's own words of it and each row and event as its owner's text, with no match on an owner's variants.
impl fmt::Display for Attention {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_unshown(f, &self.unshown)?;
        let waits = !(self.concrete.is_empty()
            && self.decisions.is_empty()
            && self.open.is_empty()
            && self.other.is_empty()
            && self.holds.is_none());
        if !waits {
            f.write_str(if self.is_whole() {
                "Nothing waits on you.\n"
            } else {
                "Nothing else waits on you, as far as the job reads.\n"
            })?;
            if !self.reversed.is_empty() {
                f.write_str("\n")?;
            }
            return write_section(f, "Reversed decisions", &self.reversed, format_reversed);
        }
        write_section(
            f,
            "Needs an edit on a concrete layer",
            &self.concrete,
            format_row,
        )?;
        write_section(f, "Open decisions", &self.decisions, |decision| {
            Plainly(decision).to_string()
        })?;
        write_section(f, "Open decisions and questions", &self.open, |event| {
            Plainly(event).to_string()
        })?;
        write_section(f, "Open findings", &self.other, format_row)?;
        if let Some(holds) = self.holds {
            f.write_str("Holds the job from settling:\n- ")?;
            fmt::Display::fmt(&holds, f)?;
            f.write_str(" holds the change slot.\n\n")?;
        }
        write_section(f, "Reversed decisions", &self.reversed, format_reversed)?;
        f.write_str(
            "Answer an event with decide or answer from a session, or commit with the trailer `",
        )?;
        fmt::Display::fmt(&AnswerTrailer, f)?;
        f.write_str(
            "`. A running host takes the answer of a commit that changes nothing at once, even while a change runs.\n",
        )
    }
}

/// Why a line of a file reads as it does: the file and line, the repository's blame of it with the cause its land names, the messages of any commits the land read, the rulings behind that land, and with no cause the open rows on its file.
#[derive(Clone, Debug)]
pub struct WhyLine {
    pub(crate) path: RepoPath,
    pub(crate) line: NonZeroUsize,
    pub(crate) blamed: Blamed<LandReason>,
    pub(crate) read_messages: Vec<(CommitId, Option<CommitMessage>)>,
    pub(crate) rulings: Vec<Event>,
    pub(crate) rows: Vec<Row>,
    pub(crate) unshown: Vec<Unshown>,
}

impl WhyLine {
    /// Whether everything that can say why the line reads so was read.
    #[must_use]
    pub fn is_whole(&self) -> bool {
        self.unshown.is_empty()
    }
}

/// The first ten characters of a commit's text, as a person reads it.
fn short(commit: &str) -> &str {
    commit.get(..10).unwrap_or(commit)
}

/// Writes `text` followed by a newline if it does not already end with one.
fn write_line_terminated(f: &mut fmt::Formatter<'_>, text: &str) -> fmt::Result {
    f.write_str(text)?;
    if !text.ends_with('\n') {
        f.write_str("\n")?;
    }
    Ok(())
}

/// Writes the cause of a land, followed by each read commit's message when the cause names read commits.
fn write_cause(
    f: &mut fmt::Formatter<'_>,
    cause: &fair_project::Cause<LandReason>,
    read_messages: &[(CommitId, Option<CommitMessage>)],
) -> Result<bool, fmt::Error> {
    let commits = cause.read_commits();
    if commits.is_empty() {
        f.write_str("The host landed it, and its cause is: ")?;
        fmt::Display::fmt(cause, f)?;
        f.write_str(".\n")?;
        return Ok(false);
    }
    f.write_str("The host landed it, and its cause is: ")?;
    for (i, commit) in commits.iter().enumerate() {
        if i > 0 {
            f.write_str(", ")?;
        }
        fmt::Display::fmt(commit, f)?;
    }
    f.write_str(".\n")?;
    let mut more = false;
    for commit in commits {
        let id = commit.to_string();
        f.write_str("\n")?;
        f.write_str(short(&id))?;
        f.write_str(":\n")?;
        let found = read_messages
            .iter()
            .find(|(id, _)| id == commit)
            .and_then(|(_, message)| message.as_ref());
        match found {
            Some(message) => {
                let text = message.to_string();
                write_line_terminated(f, &text)?;
            }
            None => f.write_str("The commit is not in this clone.\n")?,
        }
        more = true;
    }
    Ok(more)
}

/// Why the line reads so, in the person's words: the land's reason as the engine's own phrase of it, with no match on its variants.
impl fmt::Display for WhyLine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let commit_text = self.blamed.commit.to_string();
        fmt::Display::fmt(&self.path, f)?;
        f.write_str(":")?;
        fmt::Display::fmt(&self.line, f)?;
        f.write_str(" `")?;
        fmt::Display::fmt(&self.blamed.text, f)?;
        f.write_str("` comes from ")?;
        f.write_str(short(&commit_text))?;
        f.write_str(" ")?;
        fmt::Display::fmt(&self.blamed.message.subject(), f)?;
        f.write_str(".\n")?;
        let body = self.blamed.message.body().to_string();
        if !body.is_empty() {
            f.write_str("\n")?;
            write_line_terminated(f, &body)?;
        }
        let mut more = match &self.blamed.cause {
            None => {
                f.write_str(
                    "It carries no host trailer: a person made it, or a squash dropped its trailer.\n",
                )?;
                false
            }
            Some(cause) => write_cause(f, cause, &self.read_messages)?,
        };
        if !self.rulings.is_empty() {
            f.write_str("\nDecisions behind it:\n")?;
            for ruling in &self.rulings {
                f.write_str("- ")?;
                write_indented(f, &Plainly(ruling).to_string())?;
                f.write_str("\n")?;
            }
            more = true;
        }
        if self.blamed.cause.is_none() && !self.rows.is_empty() {
            f.write_str("\nOpen findings on it:\n")?;
            for row in &self.rows {
                f.write_str("- ")?;
                write_indented(f, &format_row(row))?;
                f.write_str("\n")?;
            }
            more = true;
        }
        if !more {
            f.write_str("The event log adds nothing. A compact or finish drops what it held.\n")?;
        }
        if !self.is_whole() {
            f.write_str("\n")?;
        }
        write_unshown(f, &self.unshown)
    }
}

/// A job whose checkout is gone, with what it left in the repository: how many refs it keeps, and whether one is a tooled job's design branch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LeftJob {
    pub(crate) job: JobHash,
    refs: usize,
    design: bool,
}

impl LeftJob {
    /// The job `job`, which left `refs` refs, one its design branch when `design`.
    pub(crate) fn new(job: JobHash, refs: usize, design: bool) -> LeftJob {
        LeftJob { job, refs, design }
    }
}

/// The job and what it left, as a person reads it.
impl fmt::Display for LeftJob {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("job ")?;
        fmt::Display::fmt(&self.job, f)?;
        f.write_str(": ")?;
        fmt::Display::fmt(&self.refs, f)?;
        f.write_str(if self.refs == 1 { " ref" } else { " refs" })?;
        if self.design {
            f.write_str(", its design branch among them")?;
        }
        Ok(())
    }
}
