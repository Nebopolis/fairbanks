//! What a worker or a person states: each tool's arguments as one type
//! that the protocol, which reads and sends it, and the engine, which
//! checks and keeps it, both name. A statement that names a commit or a row
//! is generic over how it names it: the protocol's token as it was sent, or
//! the engine's own value once the host binds it. The doc comments are the
//! tools' schema.

use std::collections::BTreeMap;

use fair_base::{
    Cell, CommitOrigin, EditKind, FieldsSchema, RepoPath, ReportKind, SentWords, Unparsed,
};
use fair_ties::TieRole;
use serde::{Deserialize, Serialize};

use crate::NamedPlace;

/// What a reader, or a person's override, says of an edit: the `reading` tool's arguments, its commits named as `C`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, FieldsSchema)]
#[serde(deny_unknown_fields, bound(deserialize = "C: Ord + Deserialize<'de>"))]
pub struct Given<C: Ord> {
    /// What the edit means.
    pub intent: SentWords,
    /// The kind of each changed file.
    #[serde(default)]
    pub kinds: BTreeMap<RepoPath, EditKind>,
    /// How far the edit reaches and how finished it is.
    #[serde(default)]
    pub polish: SentWords,
    /// The parts of the edit where they differ in kind or intent.
    #[serde(default)]
    pub parts: Vec<SentWords>,
    /// The origin of each commit whose normal reading does not hold, each commit as the brief names it.
    #[serde(default)]
    pub origins: BTreeMap<C, CommitOrigin>,
}

impl<C: Ord> Default for Given<C> {
    fn default() -> Given<C> {
        Given {
            intent: SentWords::default(),
            kinds: BTreeMap::new(),
            polish: SentWords::default(),
            parts: Vec::new(),
            origins: BTreeMap::new(),
        }
    }
}

impl<C: Ord> Given<C> {
    /// Carries each commit it names through `by`.
    ///
    /// # Errors
    /// The first commit `by` rejects.
    pub fn try_map_commits<W: Ord, E>(
        &self,
        mut by: impl FnMut(&C) -> Result<W, E>,
    ) -> Result<Given<W>, E> {
        Ok(Given {
            intent: self.intent.clone(),
            kinds: self.kinds.clone(),
            polish: self.polish.clone(),
            parts: self.parts.clone(),
            origins: (self.origins.iter())
                .map(|(commit, origin)| Ok((by(commit)?, *origin)))
                .collect::<Result<_, E>>()?,
        })
    }
}

/// One tie row a worker states with its result, in the ties table's cells and roles.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, FieldsSchema)]
pub struct StatedTie {
    /// The design node, by its name or by the key your brief shows.
    pub node: Cell,
    /// The place in your task's deliverable: a file's path under its folder for code; leave it out for a row of no code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<Cell>,
    /// The item's symbol in the file; leave it out for a row of the whole file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<Cell>,
    /// What the code does for the node, one of the table's role words.
    #[schemars(with = "String")]
    pub role: TieRole,
    /// Why the code ties to the node.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<Cell>,
}

/// The tie rows a worker states: rows to add, and rows that no longer hold.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, FieldsSchema)]
pub struct StatedTies {
    /// Rows to add.
    #[serde(default)]
    pub add: Vec<StatedTie>,
    /// Rows that no longer hold, by node, file and item.
    #[serde(default)]
    pub remove: Vec<StatedTie>,
}

/// What a finish does with a tooled job's design.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, FieldsSchema)]
#[serde(rename_all = "snake_case")]
pub enum DesignAtFinish {
    /// Merge the job's design into the design main.
    #[default]
    Merge,
    /// Drop the job's design edits.
    Drop,
}

/// Why finished code departs from the design.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, FieldsSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum DepartureMark {
    /// The person's edit brought it.
    Direction,
    /// The worker added it, and neither the edit nor the design asks for it.
    Finished,
}

/// One place finished code departs from the design.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, FieldsSchema)]
pub(crate) struct Departure {
    /// The node's name.
    pub(crate) node: String,
    /// How the code departs.
    pub(crate) what: SentWords,
    /// Who brought it.
    pub(crate) mark: DepartureMark,
}

/// What a worker that finishes a person's edit states with its result.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, FieldsSchema)]
pub struct Departures {
    /// Each place the code departs from the design.
    #[serde(default)]
    pub(crate) list: Vec<Departure>,
    /// The edit could not be finished, so its direction carries up as the person left it.
    #[serde(default)]
    pub(crate) unfinished: bool,
}

/// Departures are a worker's words of the design, which name no object a host keeps from gc.
impl fair_base::Text for Departures {}

impl Departures {
    /// Whether the worker stated no departure and did not mark the edit unfinished.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.list.is_empty() && !self.unfinished
    }

    /// Appends each departure of `other` not already recorded and carries its unfinished flag.
    pub fn merge(&mut self, other: &Departures) {
        for item in &other.list {
            if !self.list.contains(item) {
                self.list.push(item.clone());
            }
        }
        self.unfinished |= other.unfinished;
    }
}

fair_base::words!(DepartureMark: fair_lang::FindingCites {
    DepartureMark::Direction => ["direction"],
    DepartureMark::Finished => ["finished"],
});

fair_base::words!(Departure: fair_lang::FindingCites {
    Departure { node, what, mark } => [text(node), " (", then(mark), "): ", text(what)],
});

fair_base::words!(Departures: fair_lang::FindingCites {
    Departures { list, unfinished: true } if list.is_empty() => ["unfinished"],
    Departures { list, unfinished: true } => [each(list, "; ", |item| [then(item)]), "; unfinished"],
    Departures { list, unfinished: false } => [each(list, "; ", |item| [then(item)])],
});

/// What a worker hands back with `done`, beside its workspace: the arguments `done` takes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, FieldsSchema)]
pub struct Submitted {
    /// One or two sentences on what you changed.
    pub summary: SentWords,
    /// The rows of the code ties table your work changes.
    #[serde(default)]
    pub ties: StatedTies,
    /// Only when you finish a person's edit: each place the code now departs from the design,
    /// and whether you could not finish it within the files you may write.
    #[serde(default)]
    pub departures: Departures,
}

/// Where an open finding sits, as the `finding` tool's `node` names it: a node or a path, or a dot for neither.
#[derive(Clone, Debug, PartialEq, Eq, fair_base::SavedWord, fair_base::TextSchema)]
pub enum FindingAt {
    /// Neither a node nor a path.
    Neither,
    /// A design node by its name, or a repository path.
    Named(NamedPlace),
}

/// The word for a finding about neither.
const NEITHER: &str = ".";

impl FindingAt {
    /// The place, none for neither.
    #[must_use]
    pub fn place(&self) -> Option<&NamedPlace> {
        match self {
            FindingAt::Neither => None,
            FindingAt::Named(place) => Some(place),
        }
    }
}

impl fair_base::Word for FindingAt {
    fn word(&self) -> impl std::fmt::Display + '_ {
        std::fmt::from_fn(move |f| match self {
            FindingAt::Neither => f.write_str(NEITHER),
            FindingAt::Named(place) => std::fmt::Display::fmt(&place.word(), f),
        })
    }
}

impl std::str::FromStr for FindingAt {
    type Err = Unparsed;

    fn from_str(text: &str) -> Result<FindingAt, Unparsed> {
        match text.trim() {
            NEITHER => Ok(FindingAt::Neither),
            named => named.parse().map(FindingAt::Named),
        }
    }
}

/// Non-blank words a worker sends, refused at parse time when empty or only whitespace.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, fair_base::TextSchema)]
#[serde(try_from = "SentWords", into = "SentWords")]
pub struct NonBlankWords(SentWords);

impl TryFrom<SentWords> for NonBlankWords {
    type Error = &'static str;

    fn try_from(words: SentWords) -> Result<NonBlankWords, &'static str> {
        if words.is_blank() {
            Err("must not be empty")
        } else {
            Ok(NonBlankWords(words))
        }
    }
}

impl From<NonBlankWords> for SentWords {
    fn from(words: NonBlankWords) -> SentWords {
        words.0
    }
}

impl fair_base::Word for NonBlankWords {
    fn word(&self) -> impl std::fmt::Display + '_ {
        &self.0
    }
}

impl std::fmt::Display for NonBlankWords {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.0, f)
    }
}

/// What a worker says with `finding`, its row named as `R`: it opens a row, or closes one its brief lists. Written as the `finding` tool's arguments.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, FieldsSchema)]
#[serde(untagged, try_from = "ReportRead<R>")]
pub enum Report<R> {
    /// A worker-selected diagnostic of a failed whole check. The host supplies its location.
    Diagnostic {
        /// Reference supplied by check.
        evidence: Cell,
        /// Why another task needs to change this file.
        text: NonBlankWords,
    },
    /// Closes a row its brief lists, once the change lands.
    Close {
        /// The row.
        #[serde(rename = "closes")]
        key: R,
        /// Why it no longer holds.
        #[serde(rename = "text")]
        reason: NonBlankWords,
    },
    /// Opens a row, or joins an open row of its place and kind.
    Open {
        /// Where it sits.
        #[serde(rename = "node")]
        at: FindingAt,
        /// Additional repository files that need a concrete edit.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        targets: Vec<RepoPath>,
        /// What sort of finding it is.
        kind: ReportKind,
        /// What is open.
        text: NonBlankWords,
        /// An edit that would close it, empty when none.
        #[serde(skip_serializing_if = "SentWords::is_empty")]
        suggested: SentWords,
    },
}

/// The `finding` tool's arguments as a worker gives them, whose fields and docs are the tool's schema: [`Report`]'s own form, read with its rules. A close takes only `closes` and `text`.
#[derive(Deserialize, FieldsSchema)]
#[serde(deny_unknown_fields)]
struct ReportRead<R> {
    /// A diagnostic reference from check. Give only evidence and text to request the edit.
    evidence: Option<Cell>,
    /// What is open. For an edit you cannot meet, what you tried and what you left. With closes, why the row no longer holds.
    text: NonBlankWords,
    /// The key of an open row your brief lists that this task's work makes no longer true: its place, a space and its cause, such as `^54cz7fgr reported:disagreement`. It closes when the change lands.
    closes: Option<R>,
    /// What sort of finding it is. Required unless you give closes.
    #[serde(default)]
    kind: Option<ReportKind>,
    /// The design node or file it is about, or a dot for neither. Name a design node by its name, and a file by its repository path. A hold, named the same way, says your task's work contradicts that hold, which stops it for the user. Required unless you give closes.
    #[serde(default)]
    node: Option<FindingAt>,
    /// For concrete edit needed only. List every additional file to edit as a repository path. Required with a dot. Paths in text and suggested do not route work.
    #[serde(default)]
    targets: Option<Vec<RepoPath>>,
    /// An edit that would close it, if you have one.
    #[serde(default)]
    suggested: Option<SentWords>,
}

/// A report read from the tool's arguments: a close when they name a row, else an open with its kind and place.
impl<R> TryFrom<ReportRead<R>> for Report<R> {
    type Error = &'static str;

    fn try_from(read: ReportRead<R>) -> Result<Report<R>, &'static str> {
        if let Some(evidence) = read.evidence {
            if read.node.is_some()
                || read.kind.is_some()
                || read.suggested.is_some()
                || read.targets.is_some()
                || read.closes.is_some()
            {
                return Err("a diagnostic takes only evidence and text");
            }
            return Ok(Report::Diagnostic {
                evidence,
                text: read.text,
            });
        }
        if let Some(key) = read.closes {
            if read.node.is_some()
                || read.kind.is_some()
                || read.suggested.is_some()
                || read.targets.is_some()
            {
                return Err("a close takes only closes and text");
            }
            return Ok(Report::Close {
                key,
                reason: read.text,
            });
        }
        Ok(Report::Open {
            kind: (read.kind).ok_or("a finding that closes nothing takes a kind")?,
            targets: read.targets.unwrap_or_default(),
            at: (read.node).ok_or("a finding that closes nothing takes a node")?,
            text: read.text,
            suggested: read.suggested.unwrap_or_default(),
        })
    }
}
