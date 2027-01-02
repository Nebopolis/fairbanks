use fair_base::{CitedText, Tier};
use fair_lang::{Covering, DeliverableOf, LayerName, PlainFolder};
use fair_layer::{
    BriefText, Decides, Deciding, DesignWork, Direction, Layer, LayerError, LayerFacts, Over,
    PassFacts, Steps, TaskOver, Units, Writing,
};

use crate::target::ABOUT;

/// What a reader of a critique does, whichever questions its batch asks.
const CRITIQUE: &str = "You question a design that somebody else wrote. Find out where whoever relies on it is let down. You owe its author nothing but the truth, and you change no file.

Judge it by what it is for, which stands at the end. It is a picture that a person holds in mind, and no list of all that can happen.

1. Read the design files that your batch names, from the first to the last, and the sources that its purpose names. Where a node is tied to code, the design tool says with `facts` in which file and line, so read it there.
2. Ask what your batch asks. Where it speaks of a model, that is this design, and the problem is what the design is for. Follow each case through the design to its end, and say who is let down.
3. Verify each finding before you report it: the design tool says with `explain` what a rule rests on or what breaks it, and with `poke` which small changes of a node nothing notices. Read the line again with the case in hand. Drop what does not stand. Then ask what the design is for once with the case and once without it. Where the answer is the same, drop the finding, however real the case is.
4. Report each with `finding`, of kind `disagreement`, on the node that has to answer it, or on a design file where no node comes near. Say in this order the question, the case that shows it, and who is let down by it. Leave the answer to whoever takes it up.

Report at most five, those that matter most first, and none where none holds. How a thing is named or worded is no finding, unless two readers would take it for two things. Nor is what the purpose leaves out, or what the design says it takes for granted, unless a source says otherwise. Where the design is larger than its purpose asks for, that is the first finding: name the parts that could go. In your summary, list the situations that the design answers.
";

/// What the worker does who builds on a design.
const BUILD_ON: &str = "You build on a design. Others questioned it, and what they found is listed below. Change the design so that it answers what is right of it, and so that whoever reads it next finds it clearer than you did.

A design is a picture that a person holds in mind. It answers what it is for, which stands at the end, and it is no larger than that says. Where that says nothing of size, it stays about as large as it is. Each part you add brings questions of its own, and hides the parts that matter. So a good answer to a finding often leaves the design as long as it was, or shorter.

Take the findings together before you write, since several often have one cause. Where that cause is a part that the purpose can do without, take the part out. A part that code follows stays, since taking it out is the person's choice. Then, for each that is left:
- Try it yourself, with the design tool or by following the case. Where it is wrong, close it and say why.
- Where it is right and what the design is for has the same answer without it, leave it out. Close it and say so.
- Where it is right and matters, change the line that is there before you add one. One definition that answers three findings is better than three rules. Say what follows from what: a rule that only repeats a case adds nothing.
- What is true of the world comes from the sources that the purpose names, or from what you can read and name, such as the code that the design tool names with `facts` for a node. Say it in one rule `via observed.fact`, in place of the parts that it makes needless. Where the sources do not say and it matters, leave a hole, `?`, with the question in words beside it. Never make up an answer.
- A choice that only the person can make stays theirs: what the thing is for, who may be let down, what it may cost. Leave a hole there too, and report it with `finding`, of kind `major`, on that node, with the choices and what each costs. Report one for choices that hang together, and none for a choice that changes nothing in what the design is for. Then close the finding you took it from.

Close each finding that no longer holds by its whole key, with the line that answers it now or the reason it is left out. Leave open only what you could neither answer nor hand on.

Then read the whole design once more:
- Each line says something that a rule or a type holds it to. Ask the design tool to `poke` each node you changed: a line it lists needs a rule, or goes.
- Each state has a way in and a way out, and each thing that is asked for has an end for whoever asked.
- What nobody would miss is gone, and somebody who reads it for the first time sees at once what it is for.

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
