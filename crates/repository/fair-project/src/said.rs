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
    /// What the check says of the small changes of the design.
    #[is(built = "pub(crate)")]
    Poked(crate::poke::PokesSaid),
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
        let of = |is: fn(&Sameness) -> bool| nodes.iter().filter(|node| is(&node.is)).count();
        let looks = nodes
            .iter()
            .filter(|node| matches!(node.is, Sameness::Look(_)));
        let compared = looks.filter(|node| is_compared(node)).count();
        // Those to look at first, then what is new or gone, then the rest.
        let mut nodes_said: Vec<(u8, String)> = (nodes.iter())
            .map(|node| {
                let rank = match node.is {
                    Sameness::Look(_) if is_compared(node) => 3,
                    Sameness::Look(_) => 0,
                    Sameness::New => 1,
                    Sameness::Gone => 2,
                    Sameness::Shown => 4,
                    Sameness::Respelled => 5,
                };
                (rank, said(node))
            })
            .collect();
        nodes_said.sort();
        SameSaid {
            nodes: nodes_said.into_iter().map(|(_, said)| said).collect(),
            items,
            same: of(Sameness::is_same),
            look: of(|is| matches!(is, Sameness::Look(_))) - compared,
            compared,
            new: of(|is| *is == Sameness::New),
            gone: of(|is| *is == Sameness::Gone),
        }
    }
}

impl fmt::Display for SameSaid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ItemsMoved { moved, lost } = &self.items;
        for line in lost.iter().chain(&self.nodes).chain(moved) {
            writeln!(f, "{line}")?;
        }
        let SameSaid {
            same,
            look,
            compared,
            new,
            gone,
            ..
        } = self;
        let (changed, moved, lost) = (self.nodes.len(), moved.len(), lost.len());
        writeln!(
            f,
            "{changed} nodes changed: {same} same, {look} to look at, {compared} compared, {new} new, {gone} gone; {moved} code items moved, {lost} lost"
        )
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
    /// A worker asked to confirm a node, which only the host does.
    #[is(built = "pub(crate)")]
    HostConfirms,
    /// A `tie` or an `untie` changed nothing.
    #[is(built = "pub(crate)")]
    Untied(TieRefused),
    /// `stale` compares nothing of a deliverable that does not read.
    #[is(built = "pub(crate)")]
    Uncompared(Uncompared),
    /// A reach of no edit names no design before it, and the checkout has no fork base design.
    #[is(built = "pub(crate)")]
    NoBase(NoBase),
    /// No line of the part to try can say something else.
    #[is(built = "pub(crate)")]
    NothingToPoke,
    /// The small changes of a part were asked for, and those of an edit too.
    #[is(built = "pub(crate)")]
    PokesOneOfTwo,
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
        match self {
            ProjectAnswer::Design(answer) => answer.unfound(),
            ProjectAnswer::Ties { .. }
            | ProjectAnswer::CodeTies(_)
            | ProjectAnswer::Facts { .. }
            | ProjectAnswer::Trace { .. }
            | ProjectAnswer::Outlines { .. } => &[],
        }
    }
}

impl Overlay {
    /// What the edit `edit` found, with its diff, and what `reach` says it reaches.
    #[must_use]
    pub(crate) fn of_edit(edit: &Edit, reach: ProjectReach) -> Overlay {
        Overlay {
            compared: edit.compared().clone(),
            diff: Some(edit.diff().to_owned()),
            reach,
        }
    }

    /// What `compared` found of a change between two designs, which has no diff, and what `reach` says it reaches.
    #[must_use]
    pub(crate) fn of_designs(compared: Compared, reach: ProjectReach) -> Overlay {
        Overlay {
            compared,
            diff: None,
            reach,
        }
    }

    /// Whether the change adds no error, so the check lets it be written.
    fn stands(&self) -> bool {
        self.compared.refused.is_empty()
    }

    /// Its verdict's word.
    fn verdict(&self) -> &'static str {
        if self.stands() { "checked" } else { "refused" }
    }
}

impl fmt::Display for Overlay {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.verdict())?;
        let compared = &self.compared;
        let reach = &self.reach;
        for line in (reach.design.changes.iter()).flat_map(fair_lang::Described::lines) {
            write!(f, "\nchange {line}")?;
        }
        for found in compared.refused.iter().chain(&compared.notes) {
            write!(f, "\nadds {found}")?;
        }
        for found in &compared.cleared {
            write!(f, "\nclears {found}")?;
        }
        for node in &reach.design.nodes {
            write!(f, "\nreaches {node}")?;
        }
        for line in &reach.ties {
            write!(f, "\ntie {} {}", line.node, line.link)?;
        }
        for file in &reach.files {
            write!(f, "\nfile {file}")?;
        }
        if reach.files.is_empty() && !reach.design.changes.is_empty() {
            f.write_str("\nno code: meta/ties.tsv ties no node this reaches to a file")?;
        }
        Ok(())
    }
}

impl ToolSaid {
    /// This, said of a design without the files `left_out`. A write stands as it is, since it did what it was asked.
    #[must_use]
    pub(crate) fn without(self, left_out: Vec<PathBuf>) -> ToolSaid {
        let is_write = matches!(
            self.0,
            ToolAnswer::Edited { .. } | ToolAnswer::Tied(_) | ToolAnswer::Confirmed(_)
        );
        if left_out.is_empty() || is_write {
            return self;
        }
        ToolSaid::partial(Box::new(self), left_out)
    }

    /// Whether it wrote the design folder or a table beside it.
    #[must_use]
    pub fn is_write(&self) -> bool {
        match &self.0 {
            ToolAnswer::Tied(_) | ToolAnswer::Confirmed(_) => true,
            ToolAnswer::Edited { written, .. } => written.is_some(),
            _ => false,
        }
    }

    /// Whether it answered of the whole design, for an edit made or tried, whether its check lets it be written, and for a `same`, whether the change lost no code item.
    #[must_use]
    pub fn ok(&self) -> bool {
        match &self.0 {
            ToolAnswer::Refused(_) | ToolAnswer::Partial { .. } => false,
            ToolAnswer::Read { unfound, .. } => unfound.is_empty(),
            ToolAnswer::Edited { edit, .. } => edit.checked,
            ToolAnswer::Reached(reach) => reach.stands(),
            ToolAnswer::Compared(candidates) => {
                (candidates.iter()).all(|candidate| candidate.as_ref().is_ok_and(Overlay::stands))
            }
            ToolAnswer::Reference(_)
            | ToolAnswer::Costs(_)
            | ToolAnswer::Tied(_)
            | ToolAnswer::Confirmed(_)
            | ToolAnswer::Stale(_)
            | ToolAnswer::Poked(_) => true,
            ToolAnswer::Same(same) => same.items.lost.is_empty(),
        }
    }

    /// Prints it to `out`, as JSON with `json`, and a refusal and the findings behind it as text to `err`.
    ///
    /// # Errors
    /// When `out` or `err` cannot be written.
    pub fn print(&self, json: bool, out: &mut dyn Write, err: &mut dyn Write) -> io::Result<()> {
        if json {
            return Json(self).write_line(out);
        }
        write!(out, "{}", AnswerSide(&self.0))?;
        write!(err, "{}", RefusalSide(&self.0))
    }
}

/// What the tool prints on its answer's side.
struct AnswerSide<'s>(&'s ToolAnswer);

impl fmt::Display for AnswerSide<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            ToolAnswer::Refused(_) => Ok(()),
            ToolAnswer::Read { answer, .. } => writeln!(f, "{}", answer.to_string().trim_end()),
            ToolAnswer::Edited {
                edit,
                written,
                preview,
            } => {
                if *preview || !edit.checked {
                    f.write_str(&edit.diff)?;
                }
                for found in &edit.compared.notes {
                    writeln!(f, "note {found}")?;
                }
                match written {
                    Some(dir) => {
                        for file in &edit.writes {
                            writeln!(f, "wrote {}", dir.join(file.to_string()).display())?;
                        }
                        for file in &edit.removes {
                            writeln!(f, "removed {}", dir.join(file.to_string()).display())?;
                        }
                    }
                    None if edit.checked => f.write_str("checked; a preview writes nothing\n")?,
                    None => {}
                }
                Ok(())
            }
            ToolAnswer::Reached(reach) => writeln!(f, "{reach}"),
            ToolAnswer::Compared(candidates) => {
                for (n, candidate) in candidates.iter().enumerate() {
                    let gap = if n == 0 { "" } else { "\n" };
                    writeln!(f, "{gap}== candidate {}", n + 1)?;
                    match candidate {
                        Ok(reach) => write!(f, "{reach}")?,
                        Err(why) => write!(f, "{why}")?,
                    }
                }
                writeln!(f)
            }
            ToolAnswer::Reference(text) => writeln!(f, "{}", text.to_string().trim_end()),
            ToolAnswer::Costs(costs) => write!(f, "{costs}"),
            ToolAnswer::Tied(changed) => write!(f, "{changed}"),
            ToolAnswer::Confirmed(confirmed) => write!(f, "{confirmed}"),
            ToolAnswer::Stale(stale) => write!(f, "{stale}"),
            ToolAnswer::Same(same) => write!(f, "{same}"),
            ToolAnswer::Poked(pokes) => write!(f, "{pokes}"),
            ToolAnswer::Partial { said, .. } => write!(f, "{}", AnswerSide(&said.0)),
        }
    }
}

/// What the tool prints on its refusal's side: why it refused, the names a read did not find, an edit's errors.
struct RefusalSide<'s>(&'s ToolAnswer);

impl fmt::Display for RefusalSide<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            ToolAnswer::Refused(why) => writeln!(f, "{why}"),
            ToolAnswer::Read { unfound, .. } => {
                for why in unfound {
                    writeln!(f, "{why}")?;
                }
                Ok(())
            }
            ToolAnswer::Edited { edit, .. } if !edit.checked => {
                let refused = &edit.compared.refused;
                writeln!(
                    f,
                    "refused: the edit adds {} errors, and nothing was written",
                    refused.len()
                )?;
                for found in refused {
                    writeln!(f, "{found}")?;
                }
                Ok(())
            }
            ToolAnswer::Partial { said, left_out } => {
                write!(f, "{}", RefusalSide(&said.0))?;
                for file in left_out {
                    writeln!(f, "left out, as it does not read: {}", file.display())?;
                }
                Ok(())
            }
            ToolAnswer::Edited { .. }
            | ToolAnswer::Reached(_)
            | ToolAnswer::Compared(_)
            | ToolAnswer::Reference(_)
            | ToolAnswer::Costs(_)
            | ToolAnswer::Tied(_)
            | ToolAnswer::Confirmed(_)
            | ToolAnswer::Stale(_)
            | ToolAnswer::Same(_)
            | ToolAnswer::Poked(_) => Ok(()),
        }
    }
}

/// What a worker reads of a call: its answer, then its refusal.
impl fmt::Display for ToolSaid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", AnswerSide(&self.0), RefusalSide(&self.0))
    }
}

fair_base::typed_text!(ToolSaid);

// Why the design tool did not answer, each error it wraps passed on.
fair_base::error!(ToolRefused(ToolRefusal): fair_lang::FindingCites {
    ToolRefusal::NoEdits => ["this folder takes no edit, so an edit runs only with preview"],
    ToolRefusal::NoTies => ["this folder takes no edit, so no row is written or removed"],
    ToolRefusal::HostConfirms => [
        "only the host records that a node was compared, so say in your summary what you compared"
    ],
    ToolRefusal::Untied(why) => [text(why)],
    ToolRefusal::Uncompared(why) => [text(why)],
    ToolRefusal::NoBase(why) => [
        "no design to reach from (",
        then(why),
        "): name its folder with --base",
    ],
    ToolRefusal::NothingToPoke => ["nothing there can say something else by a small change"],
    ToolRefusal::PokesOneOfTwo => [
        "name a scope or ask for what changed, not both"
    ],
    ToolRefusal::Project(why) => [source(why)],
    ToolRefusal::Language(why) => [source(why)],
    ToolRefusal::Outline(why) => ["the outlines do not read: ", then(why)],
});

impl From<ToolRefused> for ToolSaid {
    fn from(why: ToolRefused) -> ToolSaid {
        ToolSaid::refused(why)
    }
}

impl From<ProjectError> for ToolRefused {
    fn from(why: ProjectError) -> ToolRefused {
        ToolRefused::project(why)
    }
}

impl From<fair_lang::Error> for ToolRefused {
    fn from(why: fair_lang::Error) -> ToolRefused {
        ToolRefused::language(why)
    }
}
