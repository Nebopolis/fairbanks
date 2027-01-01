use std::collections::{BTreeMap, BTreeSet};

use fair_base::{
    Cited, CitedText, DesignFile, FileOf, NodeKey, RepoEntry, RepoPath, ShortHash, Word as _,
};
use fair_form::Format;
use fair_lang::{FindingCites, LayerName};
use fair_project::{CodeCommit, Compared, Due, Repository};
use fair_ties::TieRole;

use crate::error::Laid;
use crate::stage::StageKey;
use crate::{DesignWork, LayerError, LayerWords, Over, Teller, UnitKey};

/// One commit of the job branch, as a pass reads the history: the paths it changed.
#[derive(Clone, Debug)]
pub struct Commit {
    commit: CodeCommit,
    paths: Vec<RepoPath>,
}

impl Commit {
    /// The paths it changed.
    #[must_use]
    pub fn paths(&self) -> &[RepoPath] {
        &self.paths
    }
}

/// The history of the job branch a pass reads, newest first. The engine's face gives one over its repository and the branch's code head.
pub struct History<'r> {
    repository: &'r Repository,
    head: &'r CodeCommit,
}

impl<'r> History<'r> {
    /// The history of `repository` up to its code commit `head`.
    pub(crate) fn of(repository: &'r Repository, head: &'r CodeCommit) -> History<'r> {
        History { repository, head }
    }

    /// The `limit` newest commits, each with the paths it changed.
    ///
    /// # Errors
    /// Git fails.
    pub fn recent(&self, limit: usize) -> Result<Vec<Commit>, LayerError> {
        let recent = (self.repository.recent_paths(self.head, limit))
            .map_err(|why| LayerError(Laid::Project(why)))?;
        Ok((recent.into_iter())
            .map(|(commit, paths)| Commit { commit, paths })
            .collect())
    }

    /// The file at `path` just before `commit` changed it, read as `F`; none when it was not there.
    ///
    /// # Errors
    /// Git fails.
    pub fn read_before<F: Format>(
        &self,
        commit: &Commit,
        path: &RepoPath,
    ) -> Result<FileOf<F>, LayerError> {
        let read = || match self.repository.parent(&commit.commit)? {
            Some(parent) => self.repository.read_in::<_, F>(&parent, path),
            None => Ok(FileOf::Absent),
        };
        read().map_err(|why| LayerError(Laid::Project(why)))
    }
}

/// What a pass reads beside its deliverable and its layer's shape. Only the engine's face makes one.
#[derive(Clone, Copy)]
#[non_exhaustive]
pub struct PassFacts<'a> {
    /// The history.
    pub history: &'a History<'a>,
}

/// One batch of a pass: the stage (deliverable and pass layer) it decides over, the part of it, what its worker reads, and what its worker may write. A saved task of a pass holds its batch.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Batch {
    stage: StageKey,
    part: UnitKey,
    text: crate::LayerWords,
    grant: Vec<RepoEntry>,
    #[serde(default, skip_serializing_if = "Asks::is_decision")]
    asks: Asks,
}

/// What a batch asks of its worker.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum Asks {
    /// A decision of the pass, as its text says.
    #[default]
    Decision,
    /// Work on the design about these nodes, each with the hash of what there was to see of it as the batch was cut. Work on the whole design is about its deliverable.
    Design {
        work: DesignWork,
        about: BTreeMap<NodeKey, ShortHash>,
    },
}

impl Asks {
    fn is_decision(&self) -> bool {
        matches!(self, Asks::Decision)
    }
}

/// The batch that writes the design of `over`'s deliverable again, asked by the layer `by`: its worker may write each design file that holds one of the deliverable's nodes, and any file of a folder that holds no other design.
/// None for a deliverable with no node.
pub(crate) fn rework(
    over: &Over<'_>,
    by: &LayerName,
    compared: &Compared<'_>,
) -> Option<(Due, Batch)> {
    let own = own_files(over)?;
    let due = if compared.reworked(over.deliverable().key) {
        Due::Changed
    } else {
        Due::Never
    };
    let asks = (fair_base::fixed!(UnitKey, "rework"), DesignWork::Rework);
    let text = listing("Write this design again:\n", &own);
    let grant = whole_grant(over, &own);
    Some((due, whole(over, by, compared, asks, (text, grant))))
}

/// The batches in which readers who did not write the design of `over`'s deliverable question it, asked by the layer `by`: one for each of [`READERS`], who read by themselves at the same time and may write nothing.
/// None for a deliverable with no node.
pub(crate) fn critiques(
    over: &Over<'_>,
    by: &LayerName,
    compared: &Compared<'_>,
) -> Vec<(Due, Batch)> {
    let Some(own) = own_files(over) else {
        return Vec::new();
    };
    (READERS.into_iter())
        .map(|(part, asked)| {
            let text = listing(&format!("{asked}\nThe design:\n"), &own);
            let asks = (part, DesignWork::Critique);
            let batch = whole(over, by, compared, asks, (text, Vec::new()));
            (Due::Never, batch)
        })
        .collect()
}

/// The batch that changes the design of `over`'s deliverable so that the findings open on it no longer hold, asked by the layer `by`, with the grant of a rework.
/// None for a deliverable with no node.
pub(crate) fn build_on(
    over: &Over<'_>,
    by: &LayerName,
    compared: &Compared<'_>,
) -> Option<(Due, Batch)> {
    let own = own_files(over)?;
    let asks = (fair_base::fixed!(UnitKey, "build_on"), DesignWork::BuildOn);
    let text = listing("Build on this design:\n", &own);
    let grant = whole_grant(over, &own);
    let batch = whole(over, by, compared, asks, (text, grant));
    Some((Due::Changed, batch))
}

/// The design files that hold a node of `over`'s deliverable; none for a deliverable with no node.
fn own_files(over: &Over<'_>) -> Option<BTreeSet<RepoPath>> {
    let own: BTreeSet<RepoPath> = (over.nodes())
        .map(|part| RepoPath::from(&part.file))
        .collect();
    (!own.is_empty()).then_some(own)
}

/// `says`, and a line for each of `files`.
fn listing(says: &str, files: &BTreeSet<RepoPath>) -> CitedText<FindingCites> {
    (files.iter()).fold(CitedText::new().text(says), |text, file| {
        (text.text("- ").cite(Cited::from(file.clone()))).text("\n")
    })
}

/// What a worker who writes the whole design in `own` may write: each of those files, and any file of a folder that holds no other design.
fn whole_grant(over: &Over<'_>, own: &BTreeSet<RepoPath>) -> Vec<RepoEntry> {
    let others: BTreeSet<RepoPath> = (over.design().parts().iter())
        .map(|part| RepoPath::from(&part.file))
        .filter(|file| !own.contains(file))
        .collect();
    let mut grant: BTreeSet<RepoEntry> = (own.iter())
        .map(|file| {
            let dir = file.dir();
            if others.iter().any(|other| dir.holds(other).is_some()) {
                RepoEntry::File(file.clone())
            } else {
                RepoEntry::Dir(dir)
            }
        })
        .collect();
    grant.insert(RepoEntry::File(RepoPath::from(&DesignFile::IDS)));
    grant.into_iter().collect()
}

/// The batch `part` that does `work` on the whole design of `over`'s deliverable, which it is about, with its text and its grant.
fn whole(
    over: &Over<'_>,
    by: &LayerName,
    compared: &Compared<'_>,
    (part, work): (UnitKey, DesignWork),
    (text, grant): (CitedText<FindingCites>, Vec<RepoEntry>),
) -> Batch {
    let deliverable = over.deliverable().key;
    let stage = StageKey {
        deliverable,
        layer: by.clone(),
    };
    let said = LayerWords::new(Teller::layer(by.clone()), text);
    let nodes = over.nodes().filter_map(|part| Some(part.as_node()?.key));
    let about = BTreeMap::from([(deliverable, compared.seen_together(nodes))]);
    Batch::new(stage, part, said, grant).asking(Asks::Design { work, about })
}

/// Who reads a design for a critique, each with the batch that asks it: one person misses what another looks for, and two answers made apart do not lean on each other.
const READERS: [(UnitKey, &str); 2] = [
    (fair_base::fixed!(UnitKey, "questions"), QUESTIONS),
    (fair_base::fixed!(UnitKey, "loopholes"), LOOPHOLES),
];

/// What the reader asks who wants to rely on the design.
const QUESTIONS: &str = "Read it as somebody who has to rely on it and knows only what it says. Write down the questions that this person brings: what happens when, who may, how many, in which order, what is left after a failure, who finds out. Then look for each answer in the design. A question it cannot answer, or answers in two ways, is a finding. So is a person, a machine or an outside system that takes part and is not there, a thing it takes for true with nothing that says so, and a claim about the world that the sources you can read contradict.";

/// What the reader asks who wants to get away with the wrong thing.
const LOOPHOLES: &str = "Read it as somebody who builds the wrong thing from it and wants nobody to notice. For each operation, rule and state, look for what still satisfies every line and lets somebody down: an operation that does nothing and answers that all went well, a rule that holds since its condition never does, a state that nothing enters or leaves, a limit that nothing keeps, two people who act at once, a failure halfway. The design tool runs it for you: ask it for a run, or whether a claim holds, before you say that it does not. Each such thing is a finding. So is a part that nobody would miss if it were gone.";

/// What the earlier rounds of a run of work on a design did.
#[derive(Clone, Debug, Default)]
pub struct AskedBefore {
    /// The nodes a worker compared, and those it added as it did.
    pub compared: BTreeSet<NodeKey>,
    /// The nodes the run asks about no more.
    pub spent: BTreeSet<NodeKey>,
    /// Whether a finding that a worker can do something about is open on the design, which is all that building on it takes up.
    pub finds: bool,
    /// How each node that a worker wrote differs now from what it said before the run, in the lines of the design's change; none for one that says again what it said.
    pub wrote: BTreeMap<NodeKey, Vec<String>>,
}

impl AskedBefore {
    /// What a comparison asks of `node`.
    fn look_at(&self, node: NodeKey) -> Look {
        if self.wrote.contains_key(&node) {
            Look::Judges
        } else if self.compared.contains(&node) {
            Look::Second
        } else {
            Look::First
        }
    }
}

/// What a comparison asks of a node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Look {
    /// Whether it is true, and what it leaves open.
    First,
    /// Whether it is true.
    Second,
    /// Whether it is true, and whether what an earlier worker of the run wrote there earns its place.
    Judges,
}

impl Look {
    const ALL: [Look; 3] = [Look::First, Look::Judges, Look::Second];

    /// The words that ask it.
    const fn asks(self) -> &'static str {
        match self {
            Look::First => FIRST_LOOK,
            Look::Second => SECOND_LOOK,
            Look::Judges => JUDGING_LOOK,
        }
    }
}

/// What a comparison asks of the nodes no worker of its run compared or added.
const FIRST_LOOK: &str =
    "Compare each of these nodes with its code, and look for what it leaves open:\n";

/// What a comparison asks of the nodes an earlier worker of its run compared or added. That worker looked for what they leave open, and were each one after it to look again, the run would end only once somebody finds nothing to add.
const SECOND_LOOK: &str = "An earlier worker compared these nodes or added them, and what there is to see of them changed as it did or since. Say of each only whether what it states now is true of its code, and correct one only where it states something false. Do not look again for what they leave open, and change no node that is not in this batch:\n";

/// What a comparison asks of the nodes an earlier worker of its run added or changed. That worker was asked what is missing, so another one is asked what is too much, and adds nothing.
const JUDGING_LOOK: &str = "An earlier worker of this run added or changed these nodes, and you judge what it wrote. Each is given with its code and with how it differs from what the design said before. Say first whether what it states now is true of its code, and correct it where it is not. Then say whether it earns its place. Name a wrong program that the design allowed before and forbids now, and the code outside the tests that would then let somebody down.
- Where you can name both, it stays, with both in one line of your summary. A true promise that a caller counts on stays, also where it is long or where the code would be hard to get wrong. Where a line that was there before can say it, say it there.
- Where what the design said before was false of the code, the correction stays, in the fewest words that are true.
- Where you cannot name both, take it out: give the node its earlier words again, and remove what nothing else uses then. The host drops the rows of what you take out. It forbids nothing new where a definition or another line already settles what it says. How a value prints, how a message reads and when two values compare equal let nobody down, unless what is written is kept and read again later. Code that prints a value only to take its own text apart is at fault, which is a `finding`. An item of the code that loses its last node takes the node that carried it before, or a row of role `none` with the reason.
- Where the check `design` cannot decide the shorter words, keep the words that it decided, and do not look for others.
Do not look for what else these nodes leave open, add nothing of your own, and change no node that is not in this batch:\n";

/// A node a comparison asks about: why it is due, and the hash of what there is to see of it.
type Asked = (Due, NodeKey, ShortHash);

/// The batches that compare the nodes of `over` due it by `compared` with their code, and those that `before.wrote` holds, asked by the layer `by`. Each takes design files whole, as many as ask about at most `room` nodes together, so one worker reads what belongs together and no two write one file. A file asks about at most `room` nodes, those that changed first and none of `before.spent`. A batch is due as its first node, and its text asks of each node what [`AskedBefore::look_at`] says.
///
/// # Errors
/// A file a row names does not read.
pub(crate) fn comparisons(
    over: &Over<'_>,
    by: &LayerName,
    room: usize,
    compared: &Compared<'_>,
    before: &AskedBefore,
) -> Result<Vec<(Due, Batch)>, LayerError> {
    let mut files: BTreeMap<RepoPath, Vec<Asked>> = BTreeMap::new();
    for part in over.nodes() {
        let Some(node) = part.as_node().map(|node| node.key) else {
            continue;
        };
        if before.spent.contains(&node) {
            continue;
        }
        // Nobody would look again at an addition that no row ties to code, so it is asked about for what it says.
        let written = || Some((Due::Changed, compared.seen(node)?));
        let judged = before.look_at(node) == Look::Judges;
        if let Some((due, seen)) = (compared.due(node)).or_else(|| written().filter(|_| judged)) {
            (files.entry(RepoPath::from(&part.file)).or_default()).push((due, node, seen));
        }
    }
    let room = room.max(1);
    let mut held: Vec<BTreeMap<RepoPath, Vec<Asked>>> = Vec::new();
    for (file, mut nodes) in files {
        // A stable sort, so nodes due alike keep the design's order.
        nodes.sort_by_key(|(due, _, _)| *due);
        nodes.truncate(room);
        let fits = |files: &&mut BTreeMap<RepoPath, Vec<Asked>>| {
            files.values().map(Vec::len).sum::<usize>() + nodes.len() <= room
        };
        match held.last_mut().filter(fits) {
            Some(files) => {
                files.insert(file, nodes);
            }
            None => held.push(BTreeMap::from([(file, nodes)])),
        }
    }
    let mut batches = Vec::new();
    for files in held {
        let nodes = || files.values().flatten().copied();
        let Some((due, first, seen)) = nodes().min_by_key(|(due, _, _)| *due) else {
            continue;
        };
        let mut text = CitedText::new();
        for look in Look::ALL {
            let mut asked = Some(look.asks());
            for (file, nodes) in &files {
                let mut nodes = (nodes.iter())
                    .map(|(_, node, _)| *node)
                    .filter(|node| before.look_at(*node) == look)
                    .peekable();
                if nodes.peek().is_none() {
                    continue;
                }
                text = text.text(asked.take().unwrap_or_default());
                text = (text.text("\nOf ").cite(Cited::from(file.clone()))).text(":\n");
                for node in nodes {
                    text = with_code(text, over, node)?;
                    for line in before.wrote.get(&node).into_iter().flatten() {
                        text = text.text("  - ").text(line).text("\n");
                    }
                }
            }
        }
        let stage = StageKey {
            deliverable: over.deliverable().key,
            layer: by.clone(),
        };
        let part = UnitKey::of_seen(first, seen);
        let said = LayerWords::new(Teller::layer(by.clone()), text);
        // A correction that adds a part mints its id, and the rows of two workers' ids meet nowhere.
        let ids = RepoPath::from(&DesignFile::IDS);
        let about = nodes().map(|(_, node, seen)| (node, seen)).collect();
        let grant = (files.into_keys().chain([ids]))
            .map(RepoEntry::File)
            .collect();
        let batch = Batch::new(stage, part, said, grant).asking(Asks::Design {
            work: DesignWork::Compare,
            about,
        });
        batches.push((due, batch));
    }
    Ok(batches)
}

/// `text` and a line of `node` with the code its rows name.
///
/// # Errors
/// A file a row names does not read.
fn with_code(
    mut text: CitedText<FindingCites>,
    over: &Over<'_>,
    node: NodeKey,
) -> Result<CitedText<FindingCites>, LayerError> {
    text = text
        .text("- ")
        .cite(over.design().shown(node).cited())
        .text(":");
    let rows = (over.node_rows(node)?)
        .filter(|row| TieRole::TIED.contains(&row.tie().role()))
        .filter_map(|row| Some((row, row.code_path()?)));
    for (at, (row, path)) in rows.enumerate() {
        text = text.text(if at == 0 { " " } else { ", " });
        if let Some(item) = row.item() {
            text = text.text(&format!("`{}` in ", item.name()));
        }
        text =
            (text.cite(Cited::from(path.clone()))).text(&format!(" ({})", row.tie().role().word()));
    }
    Ok(text.text("\n"))
}

impl Batch {
    /// The batch `part` of `stage`, whose worker reads `text` and may write `grant`.
    pub(crate) fn new(
        stage: StageKey,
        part: UnitKey,
        text: crate::LayerWords,
        grant: Vec<RepoEntry>,
    ) -> Batch {
        Batch {
            stage,
            part,
            text,
            grant,
            asks: Asks::default(),
        }
    }

    /// The batch, asking `asks`.
    fn asking(self, asks: Asks) -> Batch {
        Batch { asks, ..self }
    }

    /// The work on the design it asks; none for a decision of a pass, whose worker may not write the design.
    #[must_use]
    pub fn design_work(&self) -> Option<DesignWork> {
        match &self.asks {
            Asks::Decision => None,
            Asks::Design { work, .. } => Some(*work),
        }
    }

    /// The nodes its work on the design is about, each with the hash of what there was to see of it as the batch was cut; none for a decision of a pass.
    #[must_use]
    pub fn about(&self) -> Option<&BTreeMap<NodeKey, ShortHash>> {
        match &self.asks {
            Asks::Decision => None,
            Asks::Design { about, .. } => Some(about),
        }
    }

    /// The deliverable and pass layer its part lies in.
    #[must_use]
    pub fn stage(&self) -> &StageKey {
        &self.stage
    }

    /// The batch, as the pass names it.
    #[must_use]
    pub fn part(&self) -> &UnitKey {
        &self.part
    }

    /// What its worker reads, by its layer.
    #[must_use]
    pub fn text(&self) -> &crate::LayerWords {
        &self.text
    }

    /// What its worker may write, its task's grant.
    #[must_use]
    pub fn grant(&self) -> &[RepoEntry] {
        &self.grant
    }

    /// The nodes its worker compares with their code, as [`Batch::about`] gives them; none for a batch that compares nothing.
    #[must_use]
    pub fn compares(&self) -> Option<&BTreeMap<NodeKey, ShortHash>> {
        (self.about()).filter(|_| self.design_work() == Some(DesignWork::Compare))
    }

    /// The deliverable whose design its worker writes again, as [`Batch::about`] gives it; none for any other batch.
    #[must_use]
    pub fn reworks(&self) -> Option<&BTreeMap<NodeKey, ShortHash>> {
        (self.about()).filter(|_| self.design_work() == Some(DesignWork::Rework))
    }
}
