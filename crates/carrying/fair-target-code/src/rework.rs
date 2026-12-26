//! The rework of a crate's design: one worker writes it again from its story
//! down, so that it says the same in less, and writes no code. The engine
//! refuses a result that the design check fails, that takes more to say it or
//! that leaves an item with no node, and this layer one that leaves a definition
//! with no code named.

use fair_base::{CitedText, Tier};
use fair_lang::{FindingCites, Part};
use fair_layer::{
    Accepting, BriefText, Decides, Deciding, DesignWork, Direction, Layer, LayerError, LayerFacts,
    Offered, Over, PassFacts, Steps, TaskOver, Units, Writing,
};
use fair_ties::TieRole;

use crate::bodies::refuse_duplicate_carries;
use crate::krate::{Crate, CrateOf};
use crate::parts;
use crate::stages::CodeLayer;

/// What a finished design is, and how to get there.
const RULES: &str = "A design is finished when somebody who knows nothing of the code reads it from its first file and learns what the crate assumes, what it is for and how it gets there. Each thing they follow gives more detail, down to the algorithms, maps and state machines that decide what happens. It says this by what it states: it reads as well with every comment, text and name taken away. It says each thing once. Another design can import it as it stands.

Work in this order:
1. Read what the crate's callers use of it, then write the story, before you read the design files: who takes part, what each knows, what is promised to whom, and what is taken on trust from the outside. It is one small machine or a few functions, on one page. It goes at the top of the first file. It names each state a thing can be in and what moves it from one to the next, or that the outside does.
2. Read the design files as a list of facts, and the code each is tied to. Write new text under the story. Do not edit the old text line by line.
3. Go down one layer at a time. Give each operation one function that decides for one thing, with a body wherever the answer can be worked out. A function with no body promises all that somebody could get wrong. The interfaces promise the story: each of their operations says what it leaves in the words of the story's own functions, what it leaves alone, and what a failure leaves. So what runs for real is held to the story, and not a test double alone, and an operation that does nothing and answers that all went well breaks a line.
4. Go through the old facts. Each is in the new text, follows from it, or is dropped because no caller relies on it.

These make a text short and keep it exact:
- An operation says what it leaves. A second function that tests whether a result is right says everything twice.
- Two operations that decide the same thing call one function for it.
- A reader is the inverse of the writer. Say how a thing is written once.
- A law over a list is stated of the step that takes one element.
- A record holds what is true of the thing. What a program keeps to be quick is not in it.
- A state has one entry for each thing in it, with all that is known of that thing. An operation that changes one entry then leaves the others alone by what it is, and the check can show it.
- A rule says what follows from several definitions together. A rule that gives back a case of one definition goes.
- What a caller counts on most is a rule beside the operation, also where a body makes it so, such as that nothing is lost and no limit is passed. An example does not say it. Where the check cannot decide a rule that is true, state a rule under each function it turns on and name those rules with `via holds_by`, or else hold it to a size with `via upto`.
- Take a type from the design that owns it. Do not copy its fields.
- State each trust in the outside once, as the contract of the function that the outside gives, and name whose word it is.
- `pub` is for what another design counts on, and nothing of how it is done. Keep each `pub` name that another design uses, with its meaning.
- A line that no rule, type or caller would miss goes.

The design says what the code does. Where the code looks wrong, say what it does and report a `finding` on the node, with the input that shows it. Write no code.

Keep the ties with the text. Each item of the crate that a node carried or tested still needs a node: state its row with `ties`, by the node's name in your text. A node may carry several items, an item may carry several nodes, and an item that decides nothing takes a row with no node and the reason. Each node of your text needs a row too, the story's most of all: name the code that makes it true, since another worker reads the two side by side. Ask the design tool for `same` to see what lost its last tie.

Run the check `design` until it passes, with no undecided rule that was decided before. It reads your files with the ties you staged, and it fails only on what your work adds. Then ask `ties` for its `preflight`, which says what else would send your result back. Your result is refused when the check fails, when the design takes more lines than it did, or when an item or a node has no row. Aim for much less than it had: a text that is only a little shorter is the old one edited. If the design already meets all of this, hand it back as it is and say so.
";

/// The rework of a crate's design, a pass whose batch the engine cuts.
pub(crate) struct Rework {
    facts: LayerFacts,
}

impl Rework {
    /// The layer `rework`.
    pub(crate) fn new() -> Rework {
        let mut facts = LayerFacts::new(CodeLayer::Rework.name());
        facts.tier = Some(Tier::STRONG);
        facts.rows.writes = TieRole::TIED.into();
        facts.rows.states = TieRole::TIED.into();
        facts.design_work = Some(DesignWork::Rework);
        Rework { facts }
    }
}

impl Layer for Rework {
    type Shape = Crate;
    type Form = fair_lang::CodeFolder;
    type Rule = fair_lang::Covering;

    fn facts(&self) -> &LayerFacts {
        &self.facts
    }

    fn shape(&self, over: &Over<'_>, own: CrateOf<'_>) -> Result<Crate, LayerError> {
        Crate::of(over, own)
    }

    /// None: its batch is the engine's.
    fn units(&self, _: &Over<'_>, _: &Crate, _: &mut Units) {}

    /// A worker's judgement per batch.
    fn steps(&self, direction: Direction) -> Steps<'_, Crate> {
        match direction {
            Direction::Carry => Steps::judgement(),
            Direction::Import | Direction::Back | Direction::Finish => Steps::none(),
        }
    }

    /// What a finished design is and how to get there; the batch's own text names its files.
    fn brief(&self, task: &TaskOver<'_, Crate>) -> Result<BriefText, LayerError> {
        let mut brief = task.new_brief();
        brief.push(CitedText::from(&format!(
            "You write the design of {} again, so that it says the same in less and tells its story.\n\n{RULES}",
            task.shape().shown()
        )));
        Ok(brief)
    }

    /// Refuses a `carries` row of a node another package carries; the engine judges the design.
    fn accept(
        &self,
        task: &TaskOver<'_, Crate>,
        offered: &Offered<'_>,
        out: &mut Writing<'_, Accepting>,
    ) -> Result<(), LayerError> {
        refuse_duplicate_carries(task, offered, out)
    }

    /// The definitions of the new text that no row ties, a private one with them: nobody could compare one with the code.
    fn owes(&self, task: &TaskOver<'_, Crate>) -> Result<Vec<CitedText<FindingCites>>, LayerError> {
        let (over, krate) = (task.over(), task.shape());
        let mut nodes = (over.nodes().filter_map(Part::as_node))
            .filter(|node| node.parent.is_none() && parts::is_placed_kind(node.kind))
            .map(|node| node.key)
            .filter(|node| !krate.is_tied_none(*node) && krate.placed_in(*node).next().is_none())
            .peekable();
        if nodes.peek().is_none() {
            return Ok(Vec::new());
        }
        let mut owed = CitedText::from(
            "No row says which code makes these true. State one with `ties` for each item that does, or, where none does, one of role `none` with the reason:",
        );
        for node in nodes {
            owed = owed.text("\n").cite(over.design().shown(node).cited());
        }
        Ok(vec![owed])
    }

    fn decides(&self) -> Option<&dyn Decides<Crate>> {
        Some(self)
    }
}

impl Decides<Crate> for Rework {
    /// Nothing: a pass a person calls ties the crate and writes none of its design.
    fn pass(
        &self,
        _: &Over<'_>,
        _: &Crate,
        _: &PassFacts<'_>,
        _: &mut Writing<'_, Deciding>,
    ) -> Result<(), LayerError> {
        Ok(())
    }

    /// The design of a crate the layers write: a person keeps the rows of a `ties_only` one.
    fn takes_design_work(&self, krate: &Crate) -> bool {
        krate.carried()
    }
}
