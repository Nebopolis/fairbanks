use fair_base::{CitedText, Tier};
use fair_lang::{Covering, DeliverableOf, LayerName, PlainFolder};
use fair_layer::{
    BriefText, Decides, Deciding, DesignWork, Direction, Layer, LayerError, LayerFacts, Over,
    PassFacts, Steps, TaskOver, Units, Writing,
};

use crate::target::ABOUT;

/// What a reader of a critique does, whichever questions its batch asks.
const CRITIQUE: &str = "You question a design that somebody else wrote. Find out where whoever relies on it is let down. You owe its author nothing but the truth, and you change no file.

1. Read the design files that your batch names, from the first to the last, and the sources that its purpose names.
2. Ask what your batch asks. Think of at least eight situations that the design does not mention: something comes late, twice, out of order, never, or while another is still open. Two do it at once. Somebody stops halfway. Follow each through the design to its end, and say who is let down.
3. Verify each finding before you report it: ask the design tool whether the rule holds and what a step leaves, and read the line again with the case in hand. Drop what does not stand.
4. Report each with `finding`, of kind `disagreement`, on the node that has to answer it, or on a design file where no node comes near. Say in this order the question, the case that shows it, and who is let down by it. Leave the answer to whoever takes it up.

Report at most eight, those that matter most first. How a thing is named or worded is no finding, unless two readers would take it for two things. Nor is what the purpose leaves out. In your summary, list the situations that the design answers.
";

/// What the worker does who builds on a design.
const BUILD_ON: &str = "You build on a design. Others questioned it, and what they found is listed below. Change the design so that it answers what is right of it, and so that whoever reads it next finds it clearer than you did.

Take the findings together before you write, since several often have one cause. Then, for each:
- Try it yourself, with the design tool or by following the case. Where it is wrong, close it and say why.
- Where it is right, change the line that is there before you add one. One definition that answers three findings is better than three rules. Say what follows from what: a rule that only repeats a case adds nothing.
- What is true of the world comes from the sources that the purpose names, or from what you can read and name. Where they do not say, leave a hole, `?`, with the question in words beside it. Never make up an answer.
- A choice that only the person can make stays theirs: what the thing is for, who may be let down, what it may cost. Leave a hole there too, and report it with `finding`, of kind `major`, on that node, with the choices and what each costs. Then close the finding you took it from.

Close each finding that no longer holds by its id, with the line that answers it now. Leave open only what you could neither answer nor hand on.

Then read the whole design once more:
- Each rule can fail: turn its condition round, or take away the line that makes it so, and see the check object.
- Each state has a way in and a way out, and each thing that is asked for has an end for whoever asked.
- What nobody would miss is gone.

Keep the name of a node that says what it said before. Run the check `design` until it passes: it fails only on what your work adds. Write no code.
";

/// A layer that works on the whole design, as a pass whose batches the engine cuts.
pub(crate) struct OnDesign {
    facts: LayerFacts,
    rules: &'static str,
}

impl OnDesign {
    /// The layer `critique`: readers who write nothing question the design.
    pub(crate) fn critique() -> OnDesign {
        OnDesign::new(
            fair_base::fixed!(LayerName, "critique"),
            DesignWork::Critique,
            CRITIQUE,
        )
    }

    /// The layer `build_on`: a worker takes up what the readers found.
    pub(crate) fn build_on() -> OnDesign {
        OnDesign::new(
            fair_base::fixed!(LayerName, "build_on"),
            DesignWork::BuildOn,
            BUILD_ON,
        )
    }

    fn new(name: LayerName, work: DesignWork, rules: &'static str) -> OnDesign {
        let mut facts = LayerFacts::new(name);
        facts.tier = Some(Tier::STRONG);
        facts.design_work = Some(work);
        OnDesign { facts, rules }
    }
}

/// What the design is for, in the words of its deliverable.
pub(crate) struct Purpose(String);

impl Layer for OnDesign {
    type Shape = Purpose;
    type Form = PlainFolder;
    type Rule = Covering;

    fn facts(&self) -> &LayerFacts {
        &self.facts
    }

    fn shape(
        &self,
        over: &Over<'_>,
        _: DeliverableOf<'_, PlainFolder, Covering>,
    ) -> Result<Purpose, LayerError> {
        Ok(Purpose(over.deliverable().text(&ABOUT).trim().to_owned()))
    }

    /// None: its batches are the engine's.
    fn units(&self, _: &Over<'_>, _: &Purpose, _: &mut Units) {}

    /// A worker's judgement per batch.
    fn steps(&self, direction: Direction) -> Steps<'_, Purpose> {
        match direction {
            Direction::Carry => Steps::judgement(),
            Direction::Import | Direction::Back | Direction::Finish => Steps::none(),
        }
    }

    /// What the design is for and how to work on it; the batch's own text names its files.
    fn brief(&self, task: &TaskOver<'_, Purpose>) -> Result<BriefText, LayerError> {
        let mut brief = task.new_brief();
        let Purpose(about) = task.shape();
        let purpose = if about.is_empty() {
            "Nobody said what this design is for. Take it from what its first file is about."
        } else {
            about.as_str()
        };
        brief.push(CitedText::from(&format!(
            "{}\nWhat the design is for: {purpose}\n",
            self.rules
        )));
        Ok(brief)
    }

    fn decides(&self) -> Option<&dyn Decides<Purpose>> {
        Some(self)
    }
}

impl Decides<Purpose> for OnDesign {
    /// Nothing: only a person's run of the layer asks for its work.
    fn pass(
        &self,
        _: &Over<'_>,
        _: &Purpose,
        _: &PassFacts<'_>,
        _: &mut Writing<'_, Deciding>,
    ) -> Result<(), LayerError> {
        Ok(())
    }
}
