use std::fmt;
use std::io::{self, Write};
use std::path::PathBuf;

use fair_form::Json;
use fair_lang::{Compared, Edit, EditSummary, SameNode, Sameness};
use serde::Serialize;

use crate::account::ItemsMoved;
use crate::{
    Confirmed, NoBase, ProjectAnswer, ProjectError, ProjectReach, Stale, TieRefused, TiesChanged,
    Uncompared,
};

#[derive(Serialize, fair_base::Is)]
#[serde(rename_all = "snake_case")]
#[is(on = ToolSaid, no_eq)]
pub(crate) enum ToolAnswer {
    /// It refused.
    #[is(built = "pub(crate)")]
    Refused(ToolRefused),
    /// A read's answer, and the language's errors for the names it found nothing at.
    #[is(built = "pub(crate)")]
    Read {
        /// The answer, as the text the tool prints.
        answer: ProjectAnswer,
        /// Why each name it was given named nothing.
        unfound: Vec<fair_lang::Error>,
    },
    /// An edit, written to the folder `written` names, or else not.
    #[is(built = "pub(crate)")]
    Edited {
        /// The edit.
        edit: EditSummary,
        /// The folder it was written to.
        written: Option<PathBuf>,
        /// It was asked as a preview.
        preview: bool,
    },
    /// What an edit, or a change between two designs, reaches.
    #[is(built = "pub(crate)")]
    Reached(Overlay),
    /// Each candidate edit, as it reaches, or why it does not read.
    #[is(built = "pub(crate)")]
    Compared(Vec<Result<Overlay, fair_lang::Error>>),
    /// A part of the language reference.
    #[is(built = "pub(crate)")]
    Reference(fair_lang::ReferencePart),
    /// What each budgeted command reads, as a table or a list of objects.
    #[is(built = "pub(crate)")]
    Costs(fair_lang::Costs),
    /// What a `tie` or an `untie` did.
    #[is(built = "pub(crate)")]
    Tied(TiesChanged),
    /// What a `confirm` recorded.
    #[is(built = "pub(crate)")]
    Confirmed(Confirmed),
    /// The nodes to look at again.
    #[is(built = "pub(crate)")]
    Stale(Stale),
    /// The nodes a change reached, and which say what they said.
    #[is(built = "pub(crate)")]
    Same(SameSaid),
    /// What it says of the files that parse, with those that do not and that it leaves out.
    #[is(built = "pub(crate)")]
    Partial {
        /// What it says.
        said: Box<ToolSaid>,
        /// The files left out.
        left_out: Vec<PathBuf>,
    },
}

/// The nodes a change reached, and the code items it moved to other nodes or lost, each as `same` prints it.
#[derive(Serialize)]
pub(crate) struct SameSaid {
    nodes: Vec<String>,
    #[serde(flatten)]
    items: ItemsMoved,
    same: usize,
    look: usize,
    compared: usize,
    new: usize,
    gone: usize,
}

impl SameSaid {
    /// What is said of `nodes`, each by `said`, `is_compared` saying whether someone compared it since, and of `items`.
    pub(crate) fn of(
        nodes: &[SameNode],
        said: impl Fn(&SameNode) -> String,
        is_compared: impl Fn(&SameNode) -> bool,
        items: ItemsMoved,
    ) -> SameSaid {
        todo!()
    }
}

impl fmt::Display for SameSaid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

/// What one call of the design tool says: an answer, or why it refused. It is written as itself, the one form `design ... --json` prints. Other crates build it and do not read which it is.
#[derive(Serialize)]
#[serde(transparent)]
pub struct ToolSaid(pub(crate) ToolAnswer);

#[derive(Debug, fair_base::Is)]
#[is(on = ToolRefused, no_eq)]
pub(crate) enum ToolRefusal {
    /// The folder takes no edit, and an edit was asked with no preview.
    #[is(built = "pub(crate)")]
    NoEdits,
    /// The folder takes no edit, and a row was to be written or removed.
    #[is(built = "pub(crate)")]
    NoTies,
    /// A `tie` or an `untie` changed nothing.
    #[is(built = "pub(crate)")]
    Untied(TieRefused),
    /// `stale` compares nothing of a deliverable that does not read.
    #[is(built = "pub(crate)")]
    Uncompared(Uncompared),
    /// A reach of no edit names no design before it, and the checkout has no fork base design.
    #[is(built = "pub(crate)")]
    NoBase(NoBase),
    /// The project refused or failed.
    #[is(built = "pub(crate)")]
    Project(ProjectError),
    /// The language refused.
    #[is(built = "pub(crate)")]
    Language(fair_lang::Error),
    /// A layer did not read the project's outlines, in its words.
    #[is(built = "pub(crate)")]
    Outline(fair_lang::FindingWords),
}

/// Why the design tool did not answer, written as its words.
#[derive(Debug, fair_base::SaidPhrase)]
pub struct ToolRefused(pub(crate) ToolRefusal);

/// What an edit's check found, its diff, and what it reaches.
#[derive(Serialize)]
pub(crate) struct Overlay {
    compared: Compared,
    /// None for a change between two designs, which has no diff.
    diff: Option<String>,
    reach: ProjectReach,
}

impl ProjectAnswer {
    /// Why each name the read was given named nothing.
    #[must_use]
    pub(crate) fn unfound(&self) -> &[fair_lang::Error] {
        todo!()
    }
}

impl Overlay {
    /// What the edit `edit` found, with its diff, and what `reach` says it reaches.
    #[must_use]
    pub(crate) fn of_edit(edit: &Edit, reach: ProjectReach) -> Overlay {
        todo!()
    }

    /// What `compared` found of a change between two designs, which has no diff, and what `reach` says it reaches.
    #[must_use]
    pub(crate) fn of_designs(compared: Compared, reach: ProjectReach) -> Overlay {
        todo!()
    }

    /// Whether the change adds no error, so the check lets it be written.
    fn stands(&self) -> bool {
        todo!()
    }

    /// Its verdict's word.
    fn verdict(&self) -> &'static str {
        todo!()
    }
}

impl fmt::Display for Overlay {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

impl ToolSaid {
    /// This, said of a design without the files `left_out`. A write stands as it is, since it did what it was asked.
    #[must_use]
    pub(crate) fn without(self, left_out: Vec<PathBuf>) -> ToolSaid {
        todo!()
    }

    /// Whether it wrote the design folder or a table beside it.
    #[must_use]
    pub fn is_write(&self) -> bool {
        todo!()
    }

    /// Whether it answered of the whole design, for an edit made or tried, whether its check lets it be written, and for a `same`, whether the change lost no code item.
    #[must_use]
    pub fn ok(&self) -> bool {
        todo!()
    }

    /// Prints it to `out`, as JSON with `json`, and a refusal and the findings behind it as text to `err`.
    ///
    /// # Errors
    /// When `out` or `err` cannot be written.
    pub fn print(&self, json: bool, out: &mut dyn Write, err: &mut dyn Write) -> io::Result<()> {
        todo!()
    }
}

/// What the tool prints on its answer's side.
struct AnswerSide<'s>(&'s ToolAnswer);

impl fmt::Display for AnswerSide<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

/// What the tool prints on its refusal's side: why it refused, the names a read did not find, an edit's errors.
struct RefusalSide<'s>(&'s ToolAnswer);

impl fmt::Display for RefusalSide<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

/// What a worker reads of a call: its answer, then its refusal.
impl fmt::Display for ToolSaid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

fair_base::typed_text!(ToolSaid);

// Why the design tool did not answer, each error it wraps passed on.
fair_base::error!(ToolRefused(ToolRefusal): fair_lang::FindingCites {
    ToolRefusal::NoEdits => ["this folder takes no edit, so an edit runs only with preview"],
    ToolRefusal::NoTies => ["this folder takes no edit, so no row is written or removed"],
    ToolRefusal::Untied(why) => [text(why)],
    ToolRefusal::Uncompared(why) => [text(why)],
    ToolRefusal::NoBase(why) => [
        "no design to reach from (",
        then(why),
        "): name its folder with --base",
    ],
    ToolRefusal::Project(why) => [source(why)],
    ToolRefusal::Language(why) => [source(why)],
    ToolRefusal::Outline(why) => ["the outlines do not read: ", then(why)],
});

impl From<ToolRefused> for ToolSaid {
    fn from(why: ToolRefused) -> ToolSaid {
        todo!()
    }
}

impl From<ProjectError> for ToolRefused {
    fn from(why: ProjectError) -> ToolRefused {
        todo!()
    }
}

impl From<fair_lang::Error> for ToolRefused {
    fn from(why: fair_lang::Error) -> ToolRefused {
        todo!()
    }
}
