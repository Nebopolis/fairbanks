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
    /// Work on the design about these nodes, each with the hash of what there was to see of it as the batch was cut. A rework is about its deliverable.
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
    let own: BTreeSet<RepoPath> = (over.nodes())
        .map(|part| RepoPath::from(&part.file))
        .collect();
    if own.is_empty() {
        return None;
    }
    let others: BTreeSet<RepoPath> = (over.design().parts().iter())
        .map(|part| RepoPath::from(&part.file))
        .filter(|file| !own.contains(file))
        .collect();
    let mut grant: BTreeSet<RepoEntry> = BTreeSet::new();
    let mut text = CitedText::new().text("Write this design again:\n");
    for file in &own {
        text = (text.text("- ").cite(Cited::from(file.clone()))).text("\n");
        let dir = file.dir();
        grant.insert(if others.iter().any(|other| dir.holds(other).is_some()) {
            RepoEntry::File(file.clone())
        } else {
            RepoEntry::Dir(dir)
        });
    }
    grant.insert(RepoEntry::File(RepoPath::from(&DesignFile::IDS)));
    let stage = StageKey {
        deliverable: over.deliverable().key,
        layer: by.clone(),
    };
    let part = fair_base::fixed!(UnitKey, "rework");
    let said = LayerWords::new(Teller::layer(by.clone()), text);
    let nodes = over.nodes().filter_map(|part| Some(part.as_node()?.key));
    let deliverable = over.deliverable().key;
    let due = if compared.reworked(deliverable) {
        Due::Changed
    } else {
        Due::Never
    };
    let batch = Batch::new(stage, part, said, grant.into_iter().collect());
    let batch = batch.asking(Asks::Design {
        work: DesignWork::Rework,
        about: BTreeMap::from([(deliverable, compared.seen_together(nodes))]),
    });
    Some((due, batch))
}

/// What the earlier rounds of a run of work on a design did.
#[derive(Clone, Debug, Default)]
pub struct AskedBefore {
    /// The nodes a worker compared, and those it added as it did.
    pub compared: BTreeSet<NodeKey>,
    /// The nodes the run asks about no more.
    pub spent: BTreeSet<NodeKey>,
}

/// What a comparison asks of the nodes no worker of its run compared or added.
const FIRST_LOOK: &str =
    "Compare each of these nodes with its code, and look for what it leaves open:\n";

/// What a comparison asks of the nodes an earlier worker of its run compared or added. That worker looked for what they leave open, and were each one after it to look again, the run would end only once somebody finds nothing to add.
const SECOND_LOOK: &str = "An earlier worker compared these nodes or added them, and what there is to see of them changed as it did or since. Say of each only whether what it states now is true of its code, and correct one only where it states something false. Do not look again for what they leave open, and change no node that is not in this batch:\n";

/// A node a comparison asks about: why it is due, and the hash of what there is to see of it.
type Asked = (Due, NodeKey, ShortHash);

/// The batches that compare the nodes of `over` due it by `compared` with their code, asked by the layer `by`. Each takes design files whole, as many as ask about at most `room` nodes together, so one worker reads what belongs together and no two write one file. A file asks about at most `room` nodes, those that changed first and none of `before.spent`. A batch is due as its first node, and its text asks less of a node of `before.compared`.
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
        if let Some((due, seen)) = compared.due(node).filter(|_| !before.spent.contains(&node)) {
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
        for (again, asked) in [(false, FIRST_LOOK), (true, SECOND_LOOK)] {
            let mut asked = Some(asked);
            for (file, nodes) in &files {
                let mut nodes = (nodes.iter())
                    .map(|(_, node, _)| *node)
                    .filter(|node| before.compared.contains(node) == again)
                    .peekable();
                if nodes.peek().is_none() {
                    continue;
                }
                text = text.text(asked.take().unwrap_or_default());
                text = (text.text("\nOf ").cite(Cited::from(file.clone()))).text(":\n");
                for node in nodes {
                    text = with_code(text, over, node)?;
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
}
