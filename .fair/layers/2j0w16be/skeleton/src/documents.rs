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
        todo!()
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
    todo!()
}

/// Writes `text` into `f`, indenting every line after the first with two spaces.
fn write_indented(f: &mut fmt::Formatter<'_>, text: &str) -> fmt::Result {
    todo!()
}

/// Writes one section heading and its items, each led by `- ` with later lines indented two spaces, when `items` is non-empty.
fn write_section<T>(
    f: &mut fmt::Formatter<'_>,
    heading: &str,
    items: &[T],
    mut item: impl FnMut(&T) -> String,
) -> fmt::Result {
    todo!()
}

/// One open row, as a person reads it.
fn format_row(row: &Row) -> String {
    todo!()
}

/// A reversed decision pair, the later then the earlier on its own line.
fn format_reversed((later, earlier): &(Event, Event)) -> String {
    todo!()
}

/// What waits on the person, in their words: each section's heading and its items, each decision as the engine's own words of it and each row and event as its owner's text, with no match on an owner's variants.
impl fmt::Display for Attention {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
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
        todo!()
    }
}

/// The first ten characters of a commit's text, as a person reads it.
fn short(commit: &str) -> &str {
    todo!()
}

/// Writes `text` followed by a newline if it does not already end with one.
fn write_line_terminated(f: &mut fmt::Formatter<'_>, text: &str) -> fmt::Result {
    todo!()
}

/// Writes the cause of a land, followed by each read commit's message when the cause names read commits.
fn write_cause(
    f: &mut fmt::Formatter<'_>,
    cause: &fair_project::Cause<LandReason>,
    read_messages: &[(CommitId, Option<CommitMessage>)],
) -> Result<bool, fmt::Error> {
    todo!()
}

/// Why the line reads so, in the person's words: the land's reason as the engine's own phrase of it, with no match on its variants.
impl fmt::Display for WhyLine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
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
        todo!()
    }
}

/// The job and what it left, as a person reads it.
impl fmt::Display for LeftJob {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}
