//! The comparisons of a crate: a worker reads each node the engine asks about
//! beside the code its rows name, and says which of the two is wrong where
//! they disagree, and what the nodes together leave open that a caller relies
//! on. It writes the design files of its batch and no code.

use fair_base::{CitedText, Tier};
use fair_layer::{
    Accepting, BriefText, Decides, Deciding, DesignWork, Direction, Layer, LayerError, LayerFacts,
    Offered, Over, PassFacts, Steps, TaskOver, Units, Writing,
};
use fair_ties::TieRole;

use crate::bodies::refuse_duplicate_carries;
use crate::krate::{Crate, CrateOf};
use crate::stages::CodeLayer;

/// The nodes one worker compares in one batch: as many as it holds in its context with their code, since it reads all of both again each time the context is cut down.
const ROOM: usize = 60;

/// How a worker compares and what it answers for each node.
const RULES: &str = "First take the nodes one at a time. Read a node's own words and write down, for yourself, what they claim: each field, case, condition, order, bound and result. Then read the code its rows name, with what that code calls where the claim rests on it, and look for an input or a sequence that makes the claim false. Do not trust a comment, a name or a test's title for either side.

Then take together the nodes that your batch asks you to look at for what they leave open, as somebody who builds the wrong thing from them and wants nobody to notice. Read of the rest of the design only what these nodes rest on. Read who calls their code, so you know what a caller relies on. List each operation of that code that a caller uses, whether or not a rule names it, and each function among these nodes that stands for the outside. Skip none, give the list in your summary with the line that holds each one's promise, and answer for each:
- What does it promise? One that does nothing and answers that all went well must break a line that you can name.
- What may change with it? The design says what stays as it was, such as every other row, file or session.
- What is its answer about? It is about the thing that was asked for. The order of a list, its repeats and what it may lack are settled where a caller relies on them.
- Which input has no case? Try the empty one, the unknown one, the one given twice and the one that does not read.
- What does a failure leave? A failure that satisfies every promise tells a caller nothing.
- Who sees a change? Two holders of one thing share it or each have a copy, and the design says which.
- What brings a thing into each state, and out of it? Where the outside does that, the design says so.
- Which code is held to it? A promise stated of a test double alone holds nothing that runs for real, so it belongs to the interface.

Answer each node in one of these ways:
- The code does what the node says: state with `ties` each row of the node that holds, by its file and item. A row whose item does not carry the node is one to remove, and code that carries it with no row is a row to add. A definition that only serves the design's own rules, and that no code does, takes one row of role `none` with that reason.
- The design is wrong: it states something false of code that does what it should, or, where you look for what the node leaves open, it is so loose that wrong code would satisfy it and let a caller down. Name that caller and what it would get wrong, and where you find none, the node holds as it is. A caller is code that runs for somebody, and a test is none. How a value prints, how a message or an error reads and when two values compare equal are no promises, unless what is written is kept and read again later: the design says what a message tells apart. Code that prints a value only to take its own text apart is at fault, which is a `finding`. Correct the node with the design tool, in the design files of this batch, then state its rows. Say what the code guarantees and no more, and keep the node's name and place. Make the line that is there say it before you add one, and where a promise takes several steps to say, give each step a named definition beside the node, so that the node still reads as one sentence. Your result is sent back where it adds a definition that nothing uses which was there before, and another worker takes out what no caller would miss. Run the check `design` before you hand back. Where it cannot decide a promise that is true, do not weaken the promise: give what it reads a body that can be worked out, state it of one step, or hold it to a size with `via upto`. Report a `finding` for what you still cannot state.
- The code is wrong: it breaks what the node demands, and the demand makes sense for the callers it has. Change nothing, and report a `finding` on the node with the input that shows it, what the design demands and what the code does.

The design says what the code is for, so do not correct a demand away because the code misses it. Where you cannot tell which side is wrong, report a finding that says so. Another worker compares each node you correct, so leave its text able to stand alone. Write no code.
";

/// The comparisons of a crate, a pass whose batches the engine cuts.
pub(crate) struct Compare {
    facts: LayerFacts,
}

impl Compare {
    /// The layer `compare`.
    pub(crate) fn new() -> Compare {
        let mut facts = LayerFacts::new(CodeLayer::Compare.name());
        facts.tier = Some(Tier::STRONG);
        facts.room = ROOM;
        facts.rows.writes = TieRole::TIED.into();
        facts.rows.states = TieRole::TIED.into();
        facts.design_work = Some(DesignWork::Compare);
        Compare { facts }
    }
}

impl Layer for Compare {
    type Shape = Crate;
    type Form = fair_lang::CodeFolder;
    type Rule = fair_lang::Covering;

    fn facts(&self) -> &LayerFacts {
        &self.facts
    }

    fn shape(&self, over: &Over<'_>, own: CrateOf<'_>) -> Result<Crate, LayerError> {
        Crate::of(over, own)
    }

    /// None: its batches are the engine's.
    fn units(&self, _: &Over<'_>, _: &Crate, _: &mut Units) {}

    /// A worker's judgement per batch.
    fn steps(&self, direction: Direction) -> Steps<'_, Crate> {
        match direction {
            Direction::Carry => Steps::judgement(),
            Direction::Import | Direction::Back | Direction::Finish => Steps::none(),
        }
    }

    /// How to compare and answer; the batch's own text names its nodes and their code.
    fn brief(&self, task: &TaskOver<'_, Crate>) -> Result<BriefText, LayerError> {
        let mut brief = task.new_brief();
        brief.push(CitedText::from(&format!(
            "You compare design nodes of {} with its code, and find where one of the two is wrong. You did not write either.\n\n{RULES}",
            task.shape().shown()
        )));
        Ok(brief)
    }

    /// Refuses a result that leaves a node of the design without an answer, a stated row or a finding, and a `carries` row of a node another package carries. A stated row the table holds stays as it is.
    fn accept(
        &self,
        task: &TaskOver<'_, Crate>,
        offered: &Offered<'_>,
        out: &mut Writing<'_, Accepting>,
    ) -> Result<(), LayerError> {
        let over = task.over();
        for node in task.facts().compares {
            // A node its worker took out has its answer, and a part with no row of its own is answered with the node it is part of.
            let Some(part) = offered.design().node(*node) else {
                continue;
            };
            if part.parent.is_some() && over.node_rows(*node)?.next().is_none() {
                continue;
            }
            let answered =
                (offered.stated().iter()).any(|row| row.node() == Some(*node) && !row.removes());
            if !answered {
                out.refuse(
                    CitedText::new()
                        .cite(offered.design().shown(*node).cited())
                        .text(" has no answer: state with `ties` the row of the code you compared it with, or report a finding on it"),
                );
            }
        }
        refuse_duplicate_carries(task, offered, out)?;
        for row in offered.stated().iter().filter(|row| !row.removes()) {
            let Some(node) = row.node() else { continue };
            let key = row.tie().row_key();
            if (over.node_rows(node)?).any(|held| held.tie().row_key() == key) {
                out.leave_row(row);
            }
        }
        Ok(())
    }

    fn decides(&self) -> Option<&dyn Decides<Crate>> {
        Some(self)
    }
}

impl Decides<Crate> for Compare {
    /// Nothing: a pass a person calls ties the crate and compares none of it.
    fn pass(
        &self,
        _: &Over<'_>,
        _: &Crate,
        _: &PassFacts<'_>,
        _: &mut Writing<'_, Deciding>,
    ) -> Result<(), LayerError> {
        Ok(())
    }

    /// The nodes of a crate the layers write: a person keeps the rows of a `ties_only` one.
    fn takes_design_work(&self, krate: &Crate) -> bool {
        krate.carried()
    }
}
