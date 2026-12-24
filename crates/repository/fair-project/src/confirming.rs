//! Which nodes to look at again: what each tied item was when someone last confirmed its tie, the design tool's `confirm` and `stale`, and the findings the design check states of them.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::num::NonZeroU32;

use fair_base::{
    Cell, DesignFile, FieldsSchema, FilesAs as _, Located, NodeKey, RepoPath, RowKey, ShortHash,
    StatedAt, StatedFinding, StatedSubject, Unreadable,
};
use fair_lang::{FindingCites, FindingWords, NodeAt, NodeName, PartKind};
use fair_ties::codes::TiesCode;
use fair_ties::{ConfirmedTable, FileAt, TiedItem, TiesAt, TiesTable};
use serde::{Deserialize, Serialize};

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
    /// Ties asked for whose code is gone.
    gone: Vec<NamedItem>,
}

impl fmt::Display for Confirmed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for item in &self.recorded {
            writeln!(f, "confirmed {item}")?;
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

/// A node with a tied item that changed, and the rules that rest on it.
#[derive(Debug, Serialize)]
struct StaleNode {
    node: String,
    changed: Vec<ChangedItem>,
    rules: Vec<NodeAt>,
}

/// What `stale` answers: each node to look at again, most rested-on first.
#[derive(Debug, Serialize)]
pub(crate) struct Stale {
    nodes: Vec<StaleNode>,
    /// Tied items someone confirmed, changed or not.
    confirmed: usize,
    /// Tied items nobody confirmed, which nothing is compared for.
    unconfirmed: usize,
}

impl fmt::Display for Stale {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for StaleNode {
            node,
            changed,
            rules,
        } in &self.nodes
        {
            writeln!(f, "{node}: {}", resting(rules.len(), "it"))?;
            for item in changed {
                writeln!(f, "  changed {item}")?;
            }
            for rule in rules {
                writeln!(f, "  {rule}")?;
            }
        }
        writeln!(
            f,
            "{} to look at again; {} confirmed, {} never confirmed",
            counted(self.nodes.len(), "node"),
            counted(self.confirmed, "tie"),
            self.unconfirmed
        )
    }
}

fn counted(count: usize, of: &str) -> String {
    format!("{count} {of}{}", if count == 1 { "" } else { "s" })
}

/// How many rules rest on `on`, in words.
fn resting(rules: usize, on: &str) -> String {
    let rest = if rules == 1 { "rests" } else { "rest" };
    format!("{} {rest} on {on}", counted(rules, "rule"))
}

/// The tied items of the design, compared with their confirmations.
struct Looked {
    changed: BTreeMap<NodeKey, Vec<ChangedItem>>,
    confirmed: usize,
    unconfirmed: usize,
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
    pub(crate) fn confirmed(&self) -> Result<ConfirmedTable, ProjectError> {
        let path = confirmed_path();
        let held = self.files().read_as::<ConfirmedTable>(&path)?.present();
        let table = held
            .map_err(|fault| Unreadable::undecodable(&path, fair_base::said!(&fault)))?
            .unwrap_or_default();
        Ok(table)
    }

    /// Each item a code row of `ties` ties a node to, as it stands, or none where it is gone.
    pub(crate) fn tied_items(&self, ties: &TiesAt) -> BTreeMap<TiedItem, Option<Standing>> {
        (self.code.iter())
            .flat_map(|code| ties.of_deliverable(code.key))
            .filter_map(|row| {
                let of = TiedItem::of(row.tie())?;
                let standing = row.item().and_then(|item| {
                    Some(Standing {
                        path: row.path()?.clone(),
                        line: item.line(),
                        hash: item.reflow_hash(),
                    })
                });
                Some((of, standing))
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
            let items = self.tied_items(&TiesAt::read(self.tied_over(ties))?);
            for of in written {
                if after.get(of).is_none()
                    && let Some(Some(standing)) = items.get(of)
                {
                    after.record(of.clone(), standing.hash);
                }
            }
        }
        after.retain_tied(ties);
        Ok((after != before).then_some(after))
    }

    /// Records the present hash of each tied item `scope` names, with the table to write.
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
        let mut confirmed = Confirmed {
            recorded: Vec::new(),
            gone: Vec::new(),
        };
        let mut asked = 0;
        for (of, standing) in self.tied_items(self.ties_at()?) {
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
                None => confirmed.gone.push(named),
                Some(standing) if table.get(&of) == Some(standing.hash) => {}
                Some(standing) => {
                    table.record(of, standing.hash);
                    confirmed.recorded.push(named);
                }
            }
        }
        if !confirmed.recorded.is_empty() {
            return Ok(Ok((confirmed, table)));
        }
        if asked == 0 {
            return refused("no tie asked for names a code item".to_owned());
        }
        if confirmed.gone.is_empty() {
            return refused(
                "each tie asked for is already confirmed as its item stands".to_owned(),
            );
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
            changed: BTreeMap::new(),
            confirmed: 0,
            unconfirmed: 0,
        };
        for (of, standing) in self.tied_items(self.ties_at()?) {
            // A gone item is `ties.gone`, and is not also stale.
            let Some(standing) = standing else { continue };
            match table.get(&of) {
                None => looked.unconfirmed += 1,
                Some(hash) => {
                    looked.confirmed += 1;
                    if hash != standing.hash {
                        looked
                            .changed
                            .entry(of.node)
                            .or_default()
                            .push(ChangedItem {
                                file: standing.path.to_string(),
                                line: standing.line,
                                item: of.item,
                            });
                    }
                }
            }
        }
        Ok(looked)
    }

    /// The rules that rest on `node`, as `design reach` finds them for a change of it: each rule that is it, reads it or a node it is part of, through any number of steps.
    // The language keeps its walk to itself, so this repeats it over what it gives.
    fn rules_resting_on(&self, node: NodeKey) -> Vec<NodeKey> {
        let design = self.design();
        let is_rule =
            |key: NodeKey| (design.node(key)).is_some_and(|part| part.kind == PartKind::Rule);
        let whole = |key: NodeKey| {
            let parent = design.node(key)?.parent?;
            (design.node(parent)?.kind != PartKind::Section).then_some(parent)
        };
        let mut reached = BTreeSet::from([node]);
        let mut todo = vec![node];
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

    /// Each node with a tied item that changed since its tie was confirmed, most rested-on first.
    ///
    /// # Errors
    /// The confirmations or a file a row names does not read.
    pub(crate) fn stale(&self) -> Result<Stale, ProjectError> {
        let looked = self.looked()?;
        let mut nodes: Vec<StaleNode> = (looked.changed.into_iter())
            .map(|(node, changed)| StaleNode {
                node: self.design().shown(node).to_string(),
                changed,
                rules: (self.rules_resting_on(node).into_iter())
                    .map(|rule| self.design().node_at(rule))
                    .collect(),
            })
            .collect();
        nodes.sort_by(|a, b| (b.rules.len(), &a.node).cmp(&(a.rules.len(), &b.node)));
        Ok(Stale {
            nodes,
            confirmed: looked.confirmed,
            unconfirmed: looked.unconfirmed,
        })
    }

    /// A gap for each node to look at again, and one for all the ties nobody confirmed. A gap fails no check.
    pub(crate) fn confirmation_findings(
        &self,
    ) -> Result<Vec<StatedFinding<FindingCites>>, ProjectError> {
        let looked = self.looked()?;
        let mut found: Vec<StatedFinding<FindingCites>> = (looked.changed.into_iter())
            .map(|(node, changed)| {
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
