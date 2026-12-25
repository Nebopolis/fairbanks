//! Which nodes to look at again: what each tied item was when someone last confirmed its tie, the design tool's `confirm` and `stale`, and the findings the design check states of them.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};
use std::num::NonZeroU32;

use fair_base::{
    Cell, DesignFile, FieldsSchema, FilesAs as _, Located, NodeKey, RepoPath, RowKey, Severity,
    ShortHash, StatedAt, StatedFinding, StatedSubject, TiedNode, Unreadable, Word as _,
};
use fair_lang::{Finding, FindingCites, FindingWords, NodeAt, NodeName, PartKind};
use fair_ties::codes::TiesCode;
use fair_ties::{CodeRole, ConfirmedTable, FileAt, Tie, TieRole, TiedItem, TiesAt, TiesTable};
use serde::{Deserialize, Serialize};

use crate::ties::AskedTies;
use crate::{NamedCodeFile, ProjectAt, ProjectError, TieRefused};

/// The file of the confirmations, beside the ties table.
pub(crate) fn confirmed_path() -> RepoPath {
    fair_base::fixed!(RepoPath, "design/meta/confirmed.tsv")
}

/// The words of a `confirm`: a node, or every tie.
#[derive(Clone, Debug, clap::Args, Serialize, Deserialize, FieldsSchema)]
pub(crate) struct ConfirmArgs {
    /// The node.
    #[arg(required_unless_present = "all", conflicts_with = "all")]
    node: Option<NodeName>,
    /// Only its ties to this code file, as `code_ties` reads it.
    file: Option<NamedCodeFile>,
    /// Only its tie to this item of the file.
    item: Option<Cell>,
    /// Every tie, as for a model just built.
    #[arg(long)]
    #[serde(default)]
    all: bool,
}

/// What `confirm` was asked to confirm.
#[derive(Clone, Debug)]
pub(crate) enum ConfirmScope {
    /// Every tie.
    All,
    /// The ties of a node, or those of them to one file or item.
    Node {
        node: NodeKey,
        file: Option<FileAt>,
        item: Option<Cell>,
    },
    /// Neither a node nor every tie.
    Unsaid,
    /// Words of one node beside every tie.
    Both,
}

/// What the code holds of a tied item.
pub(crate) enum Tied {
    /// The item, as it stands.
    Stands(Standing),
    /// Gone, as `ties.gone` states.
    Gone,
    /// No item to read, and no `ties.gone` of it.
    LeftOut,
}

/// A tied item as it stands in the code.
pub(crate) struct Standing {
    path: RepoPath,
    line: Option<NonZeroU32>,
    pub(crate) hash: ShortHash,
}

/// A node's tied item by its names.
#[derive(Debug, Serialize)]
pub(crate) struct NamedItem {
    node: String,
    file: String,
    item: Cell,
}

impl fmt::Display for NamedItem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {} {}", self.node, self.file, self.item)
    }
}

/// What a `confirm` recorded.
#[derive(Debug, Serialize)]
pub(crate) struct Confirmed {
    recorded: Vec<NamedItem>,
    /// The node someone compared with all of its code.
    compared: Option<String>,
    /// Ties asked for whose code is gone.
    gone: Vec<NamedItem>,
}

impl fmt::Display for Confirmed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for item in &self.recorded {
            writeln!(f, "confirmed {item}")?;
        }
        if let Some(node) = &self.compared {
            writeln!(f, "compared {node} with its code")?;
        }
        for item in &self.gone {
            writeln!(f, "not recorded, its code is gone: {item}")?;
        }
        Ok(())
    }
}

/// A tied item that changed since its tie was confirmed.
#[derive(Debug, Serialize)]
pub(crate) struct ChangedItem {
    file: String,
    line: Option<NonZeroU32>,
    item: Cell,
}

impl fmt::Display for ChangedItem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.file)?;
        if let Some(line) = self.line {
            write!(f, ":{line}")?;
        }
        write!(f, " {}", self.item)
    }
}

/// A tied item whose code is gone.
#[derive(Debug, Serialize)]
pub(crate) struct GoneItem {
    file: String,
    item: Cell,
}

impl fmt::Display for GoneItem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.file, self.item)
    }
}

/// A node with a tied item that changed or is gone, and the rules that rest on it.
#[derive(Debug, Serialize)]
struct StaleNode {
    node: String,
    changed: Vec<ChangedItem>,
    gone: Vec<GoneItem>,
    rules: Vec<NodeAt>,
    /// The names of `rules`, which the text lists.
    #[serde(skip)]
    rule_names: Vec<String>,
}

/// Why `stale` gives no answer: a deliverable does not read, so nothing of it is compared, as these findings say.
#[derive(Debug)]
pub(crate) struct Uncompared(Vec<Finding>);

impl fmt::Display for Uncompared {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a deliverable of the design does not read, so nothing of it was compared:")?;
        for found in &self.0 {
            write!(f, "\n{found}")?;
        }
        Ok(())
    }
}

/// What `stale` answers: each node to look at again, most rested-on first.
#[derive(Debug, Serialize)]
pub(crate) struct Stale {
    nodes: Vec<StaleNode>,
    /// Tied items someone confirmed, changed or not.
    confirmed: usize,
    /// Tied items nobody confirmed, which nothing is compared for.
    unconfirmed: usize,
    /// Tied items whose code is gone, confirmed or not.
    gone: usize,
}

impl fmt::Display for Stale {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for StaleNode {
            node,
            changed,
            gone,
            rules,
            rule_names,
        } in &self.nodes
        {
            writeln!(f, "{node}: {}", resting(rules.len(), "it"))?;
            for item in changed {
                writeln!(f, "  changed {item}")?;
            }
            for item in gone {
                writeln!(f, "  gone {item}")?;
            }
            if !rule_names.is_empty() {
                writeln!(f, "  {}", rule_names.join(", "))?;
            }
        }
        writeln!(
            f,
            "{} to look at again; {} confirmed, {} never confirmed, {} gone",
            counted(self.nodes.len(), "node"),
            counted(self.confirmed, "tie"),
            self.unconfirmed,
            self.gone
        )
    }
}

pub(crate) fn counted(count: usize, of: &str) -> String {
    format!("{count} {of}{}", if count == 1 { "" } else { "s" })
}

/// How many rules rest on `on`, in words.
fn resting(rules: usize, on: &str) -> String {
    let rest = if rules == 1 { "rests" } else { "rest" };
    format!("{} {rest} on {on}", counted(rules, "rule"))
}

/// What someone compared with the design tool's `confirm`, over one revision: the one answer to whether anybody has to look at a node and its code.
pub struct Compared<'a> {
    nodes: &'a BTreeMap<NodeKey, TiedNode>,
    /// The nodes directly inside each node.
    inside: BTreeMap<NodeKey, Vec<NodeKey>>,
    ties: AskedTies<'a>,
    table: ConfirmedTable,
}

impl<'a> ProjectAt<'a> {
    /// What someone compared, over this revision.
    ///
    /// # Errors
    /// The confirmations or a file a row names does not read.
    pub fn compared(&self) -> Result<Compared<'a>, Unreadable> {
        self.compared_by(AskedTies::Among(self.ties_at()?))
    }

    /// [`ProjectAt::compared`] of the nodes whose rows `ties` holds.
    fn compared_by(&self, ties: AskedTies<'a>) -> Result<Compared<'a>, Unreadable> {
        let nodes = self.design.tied_nodes();
        let mut inside: BTreeMap<NodeKey, Vec<NodeKey>> = BTreeMap::new();
        for (key, node) in nodes {
            if let Some(within) = node.within {
                inside.entry(within).or_default().push(*key);
            }
        }
        Ok(Compared {
            nodes,
            inside,
            ties,
            table: self.confirmed()?,
        })
    }
}

impl Compared<'_> {
    /// Whether a row ties `node` itself to the code that carries or tests it.
    fn is_tied(&self, node: NodeKey) -> bool {
        self.ties.fold(node).is_some()
    }

    /// The hash of all that someone sees who compares `node` with its code: its text, that of each node inside it but those tied themselves, and each row that ties it to code, with the hash of that code. None for a node the design lacks, or one with a row whose code is gone.
    #[must_use]
    pub fn seen(&self, node: NodeKey) -> Option<ShortHash> {
        let mut seen = String::new();
        let mut todo = vec![node];
        while let Some(at) = todo.pop() {
            let _ = writeln!(
                seen,
                "{} {}",
                at.word(),
                self.nodes.get(&at)?.fingerprint.word()
            );
            let inside = self.inside.get(&at).into_iter().flatten();
            todo.extend(inside.filter(|node| !self.is_tied(**node)));
        }
        for row in self.ties.of_node(node) {
            let role = row.tie().role();
            if !TieRole::TIED.contains(&role) && role != TieRole::code(CodeRole::PLACES) {
                continue;
            }
            if row.fallen().is_some() {
                return None;
            }
            let _ = writeln!(seen, "{}", row.tie().word());
            if let Some(code) = row.hash() {
                let _ = writeln!(seen, "{}", code.word());
            }
        }
        Some(ShortHash::wide(&seen))
    }

    /// Whether someone compared what `node` says now with its code as it stands: it, or the nearest node it is part of that has a tie, or one between.
    #[must_use]
    pub fn settles(&self, node: NodeKey) -> bool {
        self.up_to_tied(node).any(|node| {
            self.table
                .looked(node)
                .is_some_and(|seen| self.seen(node) == Some(seen))
        })
    }

    /// `node`, then each node that one is part of, up to the first that has a tie.
    fn up_to_tied(&self, node: NodeKey) -> impl Iterator<Item = NodeKey> {
        std::iter::successors(Some(node), |node| {
            let part = self.nodes.get(node).filter(|_| !self.is_tied(*node))?;
            part.within
        })
    }

    /// Whether a row ties `node`, or a node it is part of, to code.
    pub(crate) fn has_code(&self, node: NodeKey) -> bool {
        self.up_to_tied(node).any(|node| self.is_tied(node))
    }

    /// The fold of each node someone compared with its code as both are now while a row's stamp does not show it.
    #[must_use]
    pub fn unstamped(&self) -> BTreeMap<NodeKey, ShortHash> {
        (self.nodes.keys())
            .filter(|node| self.table.looked(**node).is_some())
            .filter(|node| self.ties.of_node(**node).any(|row| row.lags()))
            .filter(|node| self.settles(**node))
            .filter_map(|node| Some((*node, self.ties.fold(*node)?)))
            .collect()
    }
}

/// The tied items of one node that say to look at it again.
#[derive(Default)]
struct ToLook {
    changed: Vec<ChangedItem>,
    gone: Vec<GoneItem>,
}

/// The tied items of the design, compared with their confirmations.
struct Looked {
    nodes: BTreeMap<NodeKey, ToLook>,
    confirmed: usize,
    unconfirmed: usize,
    gone: usize,
}

impl ProjectAt<'_> {
    /// What the words of a `confirm` name.
    ///
    /// # Errors
    /// They name no node or code file.
    pub(crate) fn confirm_scope(&self, words: &ConfirmArgs) -> Result<ConfirmScope, ProjectError> {
        let ConfirmArgs {
            node,
            file,
            item,
            all,
        } = words;
        Ok(match (node, all) {
            (Some(node), false) => ConfirmScope::Node {
                node: self.key(node)?,
                file: file.as_ref().map(|file| self.file_at(file)).transpose()?,
                item: item.clone(),
            },
            (None, true) if file.is_none() && item.is_none() => ConfirmScope::All,
            (None, false) => ConfirmScope::Unsaid,
            _ => ConfirmScope::Both,
        })
    }

    /// The confirmations this revision holds, empty where it holds none.
    ///
    /// # Errors
    /// Their file is there and does not read.
    pub(crate) fn confirmed(&self) -> Result<ConfirmedTable, Unreadable> {
        let path = confirmed_path();
        let held = self.files().read_as::<ConfirmedTable>(&path)?.present();
        let table = held
            .map_err(|fault| Unreadable::undecodable(&path, fair_base::said!(&fault)))?
            .unwrap_or_default();
        Ok(table)
    }

    /// What the code holds of each item a code row of `ties` ties a node to.
    pub(crate) fn tied_items(&self, ties: &TiesAt) -> BTreeMap<TiedItem, Tied> {
        (self.code.iter())
            .flat_map(|code| ties.of_deliverable(code.key))
            .filter_map(|row| {
                let of = TiedItem::of(row.tie())?;
                let stands = row.item().zip(row.path()).map(|(item, path)| {
                    Tied::Stands(Standing {
                        path: path.clone(),
                        line: item.line(),
                        hash: item.reflow_hash(),
                    })
                });
                let held = stands.unwrap_or_else(|| {
                    if row.is_gone() {
                        Tied::Gone
                    } else {
                        Tied::LeftOut
                    }
                });
                Some((of, held))
            })
            .collect()
    }

    /// The confirmations to write after the ties become `ties` and the rows of `written` are new: each row of a tie that is gone dropped, and each new item recorded as it stands. None where nothing changes.
    ///
    /// # Errors
    /// The confirmations or a file a row names does not read.
    pub(crate) fn reconfirmed(
        &self,
        ties: &TiesTable,
        written: &BTreeSet<TiedItem>,
    ) -> Result<Option<ConfirmedTable>, ProjectError> {
        let before = self.confirmed()?;
        let mut after = before.clone();
        // A row left by a tie removed by hand is no confirmation of the tie written now.
        after.retain_tied(self.ties);
        if !written.is_empty() {
            let is_new = |tie: &Tie, _: Option<&RepoPath>| {
                TiedItem::of(tie).is_some_and(|of| written.contains(&of))
            };
            let items = self.tied_items(&TiesAt::read_where(self.tied_over(ties), is_new)?);
            for of in written {
                if after.get(of).is_none()
                    && let Some(Tied::Stands(standing)) = items.get(of)
                {
                    after.record(of.clone(), standing.hash);
                }
            }
        }
        after.retain_tied(ties);
        after.retain_nodes(self.design().tied_nodes());
        Ok((after != before).then_some(after))
    }

    /// Records the present hash of each tied item `scope` names, and for one node named whole that someone compared it with its code, with the table to write.
    ///
    /// # Errors
    /// The confirmations or a file a row names does not read.
    pub(crate) fn confirm(
        &self,
        scope: &ConfirmScope,
    ) -> Result<Result<(Confirmed, ConfirmedTable), TieRefused>, ProjectError> {
        let refused = |why: String| Ok(Err(TieRefused::Unrecorded(why)));
        let (node, file, item) = match scope {
            ConfirmScope::All => (None, None, None),
            ConfirmScope::Node { node, file, item } => (Some(*node), file.as_ref(), item.as_ref()),
            ConfirmScope::Unsaid => return refused("give a node, or --all".to_owned()),
            ConfirmScope::Both => {
                return refused("give a node, file and item, or --all, not both".to_owned());
            }
        };
        let mut table = self.confirmed()?;
        table.retain_tied(self.ties);
        table.retain_nodes(self.design().tied_nodes());
        let mut confirmed = Confirmed {
            recorded: Vec::new(),
            compared: None,
            gone: Vec::new(),
        };
        let mut asked = 0;
        let ties = match node {
            Some(node) => self.ties_of(node)?,
            None => AskedTies::Among(self.ties_at()?),
        };
        for (of, standing) in self.tied_items(&ties) {
            if node.is_some_and(|node| of.node != node)
                || file.is_some_and(|file| of.file != *file)
                || item.is_some_and(|item| of.item != *item)
            {
                continue;
            }
            asked += 1;
            let named = NamedItem {
                node: self.design().shown(of.node).to_string(),
                file: self.shown_file(&of.file),
                item: of.item.clone(),
            };
            match standing {
                Tied::Gone | Tied::LeftOut => confirmed.gone.push(named),
                Tied::Stands(standing) if table.get(&of) == Some(standing.hash) => {}
                Tied::Stands(standing) => {
                    table.record(of, standing.hash);
                    confirmed.recorded.push(named);
                }
            }
        }
        // One node named whole says that someone compared it, and no other scope does.
        let whole = node.filter(|_| file.is_none() && item.is_none());
        if let Some(node) = whole
            && let Some(seen) = self.compared_by(ties)?.seen(node)
            && table.looked(node) != Some(seen)
        {
            table.look(node, seen);
            confirmed.compared = Some(self.design().shown(node).to_string());
        }
        if !confirmed.recorded.is_empty() || confirmed.compared.is_some() {
            return Ok(Ok((confirmed, table)));
        }
        if asked == 0 && whole.is_none() {
            return refused("no tie asked for names a code item".to_owned());
        }
        if confirmed.gone.is_empty() {
            return refused("what was asked for is already confirmed as it stands".to_owned());
        }
        let gone: Vec<String> = confirmed.gone.iter().map(ToString::to_string).collect();
        refused(format!(
            "no tie asked for has a changed or new item to record, and the code of these is gone: {}",
            gone.join(", ")
        ))
    }

    fn looked(&self) -> Result<Looked, ProjectError> {
        let table = self.confirmed()?;
        let mut looked = Looked {
            nodes: BTreeMap::new(),
            confirmed: 0,
            unconfirmed: 0,
            gone: 0,
        };
        for (of, tied) in self.tied_items(self.ties_at()?) {
            match tied {
                Tied::LeftOut => {}
                // A node that is gone too has nothing to look at, and `ties.gone` states it.
                Tied::Gone if self.design().node(of.node).is_none() => {}
                Tied::Gone => {
                    looked.gone += 1;
                    looked
                        .nodes
                        .entry(of.node)
                        .or_default()
                        .gone
                        .push(GoneItem {
                            file: self.shown_file(&of.file),
                            item: of.item,
                        });
                }
                Tied::Stands(standing) => {
                    match table.get(&of) {
                        None => looked.unconfirmed += 1,
                        Some(hash) => {
                            looked.confirmed += 1;
                            if hash != standing.hash {
                                looked.nodes.entry(of.node).or_default().changed.push(
                                    ChangedItem {
                                        file: standing.path.to_string(),
                                        line: standing.line,
                                        item: of.item,
                                    },
                                );
                            }
                        }
                    }
                }
            }
        }
        Ok(looked)
    }

    /// The rules that rest on `node`: each rule declared inside it, and each that `design reach` finds for a change of it or of one of those, which is each rule that is one of them, reads one or a node it is part of, through any number of steps.
    // The language keeps its walk to itself, so this repeats it over what it gives.
    fn rules_resting_on(&self, node: NodeKey) -> Vec<NodeKey> {
        let design = self.design();
        let is_rule =
            |key: NodeKey| (design.node(key)).is_some_and(|part| part.kind == PartKind::Rule);
        let whole = |key: NodeKey| {
            let parent = design.node(key)?.parent?;
            (design.node(parent)?.kind != PartKind::Section).then_some(parent)
        };
        let inside = (design.parts().iter())
            .filter_map(|part| Some(part.as_node()?.key))
            .filter(|key| is_rule(*key) && design.declared_in(*key, node));
        let mut reached: BTreeSet<NodeKey> = inside.chain([node]).collect();
        let mut todo: Vec<NodeKey> = reached.iter().copied().collect();
        while let Some(key) = todo.pop() {
            let part_of = whole(key).filter(|_| key == node || !is_rule(key));
            for next in design.readers(key).chain(part_of) {
                if reached.insert(next) {
                    todo.push(next);
                }
            }
        }
        reached.into_iter().filter(|key| is_rule(*key)).collect()
    }

    /// The findings of each deliverable `stale` cannot compare: one the design leaves out, or a code folder that is missing under rows that tie to it.
    fn uncompared(&self) -> Result<Option<Uncompared>, ProjectError> {
        let design = self.design();
        let mut found = Vec::new();
        if !self.unplaced.is_empty() {
            // A line that rests on an error reports it under that error's own code, so every error is named.
            let checked = design.check(None, Vec::new());
            let errors =
                (checked.findings().iter()).filter(|one| one.severity() == Severity::Error);
            found.extend(errors.cloned());
        }
        let ties = self.ties_at()?;
        for code in self.code {
            if ties.of_deliverable(code.key).next().is_some() && !self.files().is_dir(&code.dir)? {
                let gone = (ties.findings().into_iter()).map(StatedFinding::widen);
                let gone = design.placed(gone.collect());
                found.extend(
                    gone.into_iter()
                        .filter(|one| one.key().code.to_string() == "ties.gone"),
                );
                break;
            }
        }
        Ok((!found.is_empty()).then_some(Uncompared(found)))
    }

    /// Each node with a tied item that changed since its tie was confirmed or is gone, most rested-on first; or why it compares nothing of a deliverable.
    ///
    /// # Errors
    /// The confirmations or a file a row names does not read.
    pub(crate) fn stale(&self) -> Result<Result<Stale, Uncompared>, ProjectError> {
        if let Some(why) = self.uncompared()? {
            return Ok(Err(why));
        }
        let looked = self.looked()?;
        let design = self.design();
        let mut nodes: Vec<StaleNode> = (looked.nodes.into_iter())
            .map(|(node, ToLook { changed, gone })| {
                let rules = self.rules_resting_on(node);
                StaleNode {
                    node: design.shown(node).to_string(),
                    changed,
                    gone,
                    rule_names: (rules.iter())
                        .map(|rule| design.shown(*rule).to_string())
                        .collect(),
                    rules: rules.into_iter().map(|rule| design.node_at(rule)).collect(),
                }
            })
            .collect();
        nodes.sort_by(|a, b| (b.rules.len(), &a.node).cmp(&(a.rules.len(), &b.node)));
        Ok(Ok(Stale {
            nodes,
            confirmed: looked.confirmed,
            unconfirmed: looked.unconfirmed,
            gone: looked.gone,
        }))
    }

    /// A gap for each node to look at again, and one for all the ties nobody confirmed. A gap fails no check.
    pub(crate) fn confirmation_findings(
        &self,
    ) -> Result<Vec<StatedFinding<FindingCites>>, ProjectError> {
        let looked = self.looked()?;
        // A gone item is `ties.gone`, and is not also stale.
        let mut found: Vec<StatedFinding<FindingCites>> = (looked.nodes.into_iter())
            .filter(|(_, look)| !look.changed.is_empty())
            .map(|(node, ToLook { changed, gone: _ })| {
                let items: Vec<String> = changed.iter().map(ToString::to_string).collect();
                let rules = self.rules_resting_on(node).len();
                let said = format!(
                    "{} changed since its tie was confirmed, and {}: look again",
                    items.join(", "),
                    resting(rules, "this node"),
                );
                let text: FindingWords = fair_base::said!(fair_base::CitedText::new().text(&said));
                let subject = StatedSubject::row(RowKey::of(&node));
                StatedFinding::new(
                    TiesCode::Stale.declared(),
                    StatedAt::Node(node),
                    subject,
                    text,
                )
            })
            .collect();
        if looked.unconfirmed > 0 {
            let said = format!(
                "{} never confirmed, so a change of the code there goes unsaid: `design confirm` records one",
                counted(looked.unconfirmed, "tie"),
            );
            let text: FindingWords = fair_base::said!(fair_base::CitedText::new().text(&said));
            let at = StatedAt::At(Located {
                file: DesignFile::Ties,
                line: None,
            });
            found.push(StatedFinding::new(
                TiesCode::Unconfirmed.declared(),
                at,
                StatedSubject::WHOLE,
                text,
            ));
        }
        Ok(found)
    }
}
