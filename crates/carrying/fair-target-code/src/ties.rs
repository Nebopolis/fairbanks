use std::collections::BTreeMap;

use fair_base::{Cell, InDeliverable, NodeKey, Tier, Word as _};
use fair_code::{ItemKey, ReadFile};
use fair_layer::{
    Accepting, BriefText, Decides, Deciding, Direction, Layer, LayerError, LayerFacts, Offered,
    Over, PassFacts, Steps, TaskOver, TiesOf, Units, Writing,
};
use fair_ties::{CodeRole, TieRole};

use crate::bodies::{refuse_duplicate_carries, refuse_placed_none};
use crate::krate::{Answer, Crate, CrateOf};
use crate::parts::AnswerName;
use crate::stages::CodeLayer;

const ROOM: usize = 20;

const RULES: &str = "A tie says that a design node and an item of code are the same thing at two levels. `carries` says the item declares or carries out the node, so someone changing the node would change this item. State no `tests` row: a test's row is stated by the task that writes the test. One item may carry many nodes, and one node many items, so add every row that holds and no others. A helper a node's item merely calls does not carry the node, and neither does code that only mentions its name. A node no item of this crate carries gets a row of role `none` with no place and a reason, unless the module map placed it in a file: a placed node needs its `carries` row. The row speaks for this crate alone. A record or enum that no item declares, though items hold its parts, gets `none` with the items that hold its parts in its reason. Each file path is relative to the crate's folder (such as `src/lib.rs`, never prefixed with the crate's repository path). In Rust files, qualify associated items with `::` (such as `Type::method`); in non-code files such as Markdown, omit `item` to tie the whole file. Tie only what the code holds now, write no file, and run no check.\n";

pub(crate) type TieRecording = (Vec<(NodeKey, InDeliverable)>, Vec<(NodeKey, Candidates)>);

pub(crate) struct Ties {
    facts: LayerFacts,
}

impl Ties {
    pub(crate) fn new() -> Ties {
        let mut facts = LayerFacts::new(CodeLayer::Ties.name());
        facts.tier = Some(Tier::LIGHT);
        facts.room = ROOM;
        facts.rows.writes = TieRole::TIED.into();
        facts.rows.states = [TieRole::code(CodeRole::CARRIES), TieRole::NONE].into();
        Ties { facts }
    }
}

fn tied(over: &Over<'_>, node: NodeKey) -> Result<bool, LayerError> {
    Ok(over
        .of_node(node)?
        .any(|row| TieRole::TIED.contains(&row.tie().role())))
}

type Candidates = Vec<(InDeliverable, Cell)>;

// Add every node before tying: an item that is a candidate for two nodes is tied to neither.
#[derive(Default)]
pub(crate) struct Answers {
    nodes: Vec<(NodeKey, CodeRole, Candidates)>,
    counts: BTreeMap<(InDeliverable, Cell), usize>,
}

impl Answers {
    // The candidate filter here must stay the same as the one in `add`.
    fn has_match<'r>(
        over: &Over<'_>,
        krate: &Crate,
        (name, kinds, _): &Answer,
        files: &[(&'r InDeliverable, &'r ReadFile)],
    ) -> Result<bool, LayerError> {
        for (file, read) in files {
            let Some(items) = read.items() else {
                continue;
            };
            let path = krate.path(file);
            for item in items.every() {
                if item.macro_generated() || !kinds.contains(&item.kind()) {
                    continue;
                }
                let Some(symbol) = item.symbol() else {
                    continue;
                };
                let matches = match name {
                    AnswerName::Ident(ident) => item.name() == Some(ident),
                    AnswerName::Symbol(sym) => format!("{}", symbol.word()) == *sym,
                };
                if !matches {
                    continue;
                }
                let key = ItemKey::new(path.clone(), symbol.clone());
                if over.of_item(&key)?.next().is_none() {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    pub(crate) fn add<'r>(
        &mut self,
        over: &Over<'_>,
        krate: &Crate,
        (node, (name, kinds, role)): (NodeKey, &Answer),
        files: impl IntoIterator<Item = (&'r InDeliverable, &'r ReadFile)>,
    ) -> Result<(), LayerError> {
        let mut found = Vec::new();
        for (file, read) in files {
            let Some(items) = read.items() else {
                continue;
            };
            let path = krate.path(file);
            for item in items.every() {
                if item.macro_generated() || !kinds.contains(&item.kind()) {
                    continue;
                }
                let Some(symbol) = item.symbol() else {
                    continue;
                };
                let matches = match name {
                    AnswerName::Ident(ident) => item.name() == Some(ident),
                    AnswerName::Symbol(sym) => format!("{}", symbol.word()) == *sym,
                };
                if !matches {
                    continue;
                }
                let key = ItemKey::new(path.clone(), symbol.clone());
                if over.of_item(&key)?.next().is_some() {
                    continue;
                }
                found.extend(key.cell().map(|cell| (file.clone(), cell)));
            }
        }
        for pair in &found {
            *self.counts.entry(pair.clone()).or_default() += 1;
        }
        self.nodes.push((node, *role, found));
        Ok(())
    }

    pub(crate) fn tie(
        self,
        rows: &mut TiesOf<'_>,
    ) -> Result<Vec<(NodeKey, Candidates)>, LayerError> {
        let (_, left) = self.tie_recording(rows)?;
        Ok(left)
    }

    pub(crate) fn tie_recording(self, rows: &mut TiesOf<'_>) -> Result<TieRecording, LayerError> {
        let mut tied = Vec::new();
        let mut left = Vec::new();
        for (node, role, items) in self.nodes {
            if let [(file, item)] = items.as_slice()
                && self.counts.get(&(file.clone(), item.clone())).copied() == Some(1)
                && rows
                    .code(node, role, file.clone(), Some(item.clone()))?
                    .is_ok()
            {
                tied.push((node, file.clone()));
                continue;
            }
            left.push((node, items));
        }
        Ok((tied, left))
    }
}

impl Layer for Ties {
    type Shape = Crate;
    type Form = fair_lang::CodeFolder;
    type Rule = fair_lang::Covering;

    fn facts(&self) -> &LayerFacts {
        &self.facts
    }

    fn shape(&self, over: &Over<'_>, own: CrateOf<'_>) -> Result<Crate, LayerError> {
        Crate::of(over, own)
    }

    fn units(&self, _: &Over<'_>, _: &Crate, _: &mut Units) {}

    fn steps(&self, direction: Direction) -> Steps<'_, Crate> {
        match direction {
            Direction::Carry => Steps::judgement(),
            Direction::Import | Direction::Back | Direction::Finish => Steps::none(),
        }
    }

    fn brief(&self, task: &TaskOver<'_, Crate>) -> Result<BriefText, LayerError> {
        let mut brief = task.new_brief();
        brief.push(fair_base::CitedText::from(&format!(
            "You tie the design nodes of {} that this batch asks about to its code. Tie each to the items that carry it, or state that no code carries it.\n\n{RULES}",
            task.shape().shown()
        )));
        Ok(brief)
    }

    fn accept(
        &self,
        task: &TaskOver<'_, Crate>,
        offered: &Offered<'_>,
        out: &mut Writing<'_, Accepting>,
    ) -> Result<(), LayerError> {
        refuse_placed_none(task, offered, out);
        refuse_duplicate_carries(task, offered, out)
    }

    fn decides(&self) -> Option<&dyn Decides<Crate>> {
        Some(self)
    }
}

fn read_module_files<'r>(
    over: &'r Over<'_>,
    krate: &'r Crate,
    list: &[&'r InDeliverable],
) -> Result<Vec<(&'r InDeliverable, &'r ReadFile)>, LayerError> {
    let mut files = Vec::new();
    for file in list {
        if let Some(read) = over.reading().read(&krate.path(file))? {
            files.push((*file, read));
        }
    }
    Ok(files)
}

impl Decides<Crate> for Ties {
    fn pass(
        &self,
        over: &Over<'_>,
        krate: &Crate,
        _: &PassFacts<'_>,
        out: &mut Writing<'_, Deciding>,
    ) -> Result<(), LayerError> {
        if !krate.carried() || !krate.has_impl_sources() {
            return Ok(());
        }
        let design = over.design();
        let modules: Vec<&InDeliverable> = krate.modules().map(|(_, file)| file).collect();
        let mut answers = Answers::default();
        for (node, answer) in krate.answered() {
            if tied(over, node)? {
                continue;
            }
            let parent = design.node(node).and_then(|part| part.parent);
            let mut placed: Vec<&InDeliverable> = krate.placed_in(node).collect();
            if placed.is_empty()
                && let Some(parent_key) = parent
            {
                placed = krate.placed_in(parent_key).collect();
            }
            let primary = if placed.is_empty() { &modules } else { &placed };
            let mut files = read_module_files(over, krate, primary)?;
            // An inherent `impl` may sit in another module than its type, so a miss in the placed files widens to all modules.
            if parent.is_some()
                && !placed.is_empty()
                && !Answers::has_match(over, krate, answer, &files)?
            {
                files = read_module_files(over, krate, &modules)?;
            }
            answers.add(over, krate, (node, answer), files)?;
        }
        for (node_key, items) in answers.tie(out.rows())? {
            if krate.owes_item(node_key) {
                continue;
            }
            let mut question = fair_base::CitedText::new().cite(design.shown(node_key).cited());
            for (at, (file, item)) in items.iter().enumerate() {
                question = question
                    .text(if at == 0 { ", perhaps " } else { " or " })
                    .text(&format!("`{item}` in `{file}`"));
            }
            out.ask(node_key, question);
        }
        Ok(())
    }

    fn unplaced(
        &self,
        over: &Over<'_>,
        _: &Crate,
        asked: &[NodeKey],
    ) -> Result<Vec<NodeKey>, LayerError> {
        let mut open = Vec::new();
        for node in asked {
            if !tied(over, *node)? {
                open.push(*node);
            }
        }
        Ok(open)
    }

    fn open_count(&self, over: &Over<'_>, krate: &Crate) -> Result<usize, LayerError> {
        if !krate.carried() {
            return Ok(0);
        }
        let mut count = 0;
        for (node, _) in krate.answered() {
            if !krate.owes_item(node) && !tied(over, node)? {
                count += 1;
            }
        }
        Ok(count)
    }
}
