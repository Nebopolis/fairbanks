//! Which nodes to look at again: what each tied item was when someone last confirmed its tie, the design tool's `confirm` and `stale`, and the findings the design check states of them.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};
use std::num::NonZeroU32;
use std::path::PathBuf;

use fair_base::{
    Cell, DesignFile, FieldsSchema, FilesAs as _, Located, NodeKey, RepoPath, RowKey, Severity,
    ShortHash, StatedAt, StatedFinding, StatedSubject, TiedNode, Unreadable, Word as _,
};
use fair_lang::{Finding, FindingCites, FindingWords, NodeAt, NodeName, PartKind};
use fair_ties::codes::TiesCode;
use fair_ties::{ConfirmedTable, FileAt, Tie, TieRole, TiedItem, TiesAt, TiesEdit, TiesTable};
use serde::{Deserialize, Serialize};

use crate::ties::AskedTies;
use crate::tying::{BadRow, rows_text};
use crate::{NamedCodeFile, ProjectAt, ProjectError, TieRefused};

/// The file of the confirmations, beside the ties table.
#[must_use]
pub fn confirmed_path() -> RepoPath {
    fair_base::fixed!(RepoPath, "design/meta/confirmed.tsv")
}

/// The words of a `confirm`: a node, a file of nodes, or every tie.
#[derive(Clone, Debug, clap::Args, Serialize, Deserialize, FieldsSchema)]
pub(crate) struct ConfirmArgs {
    /// The node.
    #[arg(required_unless_present_any = ["all", "from"], conflicts_with_all = ["all", "from"])]
    node: Option<NodeName>,
    /// Only its ties to this code file, as `code_ties` reads it.
    file: Option<NamedCodeFile>,
    /// Only its tie to this item of the file.
    item: Option<Cell>,
    /// Every tie, as for a model just built.
    #[arg(long)]
    #[serde(default)]
    all: bool,
    /// A file of nodes, `-` for standard input: node, optional file and optional item, split by tabs.
    #[arg(long, value_name = "FILE", conflicts_with = "all")]
    #[serde(skip)]
    from: Option<PathBuf>,
}

/// The ties of a node, or those of them to one file or item.
#[derive(Clone, Debug)]
struct NodeTies {
    node: NodeKey,
    file: Option<FileAt>,
    item: Option<Cell>,
}

impl NodeTies {
    /// The node, where it names all of its ties.
    fn whole(&self) -> Option<NodeKey> {
        (self.file.is_none() && self.item.is_none()).then_some(self.node)
    }

    fn holds(&self, of: &TiedItem) -> bool {
        self.node == of.node
            && self.file.as_ref().is_none_or(|file| *file == of.file)
            && self.item.as_ref().is_none_or(|item| *item == of.item)
    }
}

/// What `confirm` was asked to confirm.
#[derive(Debug)]
enum ConfirmScope {
    /// Every tie.
    All,
    /// The ties of one node.
    Node(NodeTies),
    /// The ties each line of a file names, by the line's number.
    Listed(Vec<(usize, Result<NodeTies, BadRow>)>),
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

/// Why a `confirm` recorded nothing of what it was asked.
#[derive(Debug)]
pub(crate) enum NotRecorded {
    /// It names neither a node nor every tie.
    Unsaid,
    /// It names a node beside every tie.
    Both,
    NoTie,
    Already,
    /// The code of each tie it could record is gone.
    Gone(Vec<NamedItem>),
}

impl fmt::Display for NotRecorded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NotRecorded::Unsaid => f.write_str("give a node, --from FILE or --all"),
            NotRecorded::Both => f.write_str("give a node, file and item, or --all, not both"),
            NotRecorded::NoTie => f.write_str("no tie asked for names a code item"),
            NotRecorded::Already => {
                f.write_str("what was asked for is already confirmed as it stands")
            }
            NotRecorded::Gone(items) => {
                let gone: Vec<String> = items.iter().map(ToString::to_string).collect();
                write!(
                    f,
                    "no tie asked for has a changed or new item to record, and the code of these is gone: {}",
                    gone.join(", ")
                )
            }
        }
    }
}

/// What a `confirm` recorded.
#[derive(Debug, Default, Serialize)]
pub(crate) struct Confirmed {
    recorded: Vec<NamedItem>,
    /// Each node someone compared with all of its code.
    compared: Vec<String>,
    /// Each node of a list that was recorded before as it stands now.
    already: Vec<String>,
    /// Ties asked for whose code is gone.
    gone: Vec<NamedItem>,
}

impl Confirmed {
    fn add(&mut self, other: Confirmed) {
        self.recorded.extend(other.recorded);
        self.compared.extend(other.compared);
        self.already.extend(other.already);
        self.gone.extend(other.gone);
    }
}

impl fmt::Display for Confirmed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for item in &self.recorded {
            writeln!(f, "confirmed {item}")?;
        }
        for node in &self.compared {
            writeln!(f, "compared {node} with its code")?;
        }
        for node in &self.already {
            writeln!(f, "already confirmed as it stands: {node}")?;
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

/// A node to compare with its code again, and the rules that rest on it.
#[derive(Debug, Serialize)]
struct StaleNode {
    node: String,
    /// Nobody compared the whole node with its code since one of the two changed.
    uncompared: bool,
    /// It changed since a row that ties it to code was stamped, so a host starts work on that code until someone compares the two.
    starts_work: bool,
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
            uncompared,
            starts_work,
            changed,
            gone,
            rules,
            rule_names,
        } in &self.nodes
        {
            writeln!(f, "{node}: {}", resting(rules.len(), "it"))?;
            if *uncompared {
                writeln!(
                    f,
                    "  nobody compared the whole node with its code since one of them changed"
                )?;
            }
            if *starts_work {
                writeln!(
                    f,
                    "  its text changed, so a host starts work on its code until someone compares them"
                )?;
            }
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
        let starting = self.nodes.iter().filter(|node| node.starts_work).count();
        write!(f, "{} to look at again", counted(self.nodes.len(), "node"))?;
        if starting > 0 {
            write!(f, ", {starting} of which a host starts work on")?;
        }
        writeln!(
            f,
            "; {} confirmed, {} never confirmed, {} gone",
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

/// Why a node is due a comparison with its code.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Due {
    /// Someone compared the two, and one of them changed since.
    Changed,
    /// Nobody compared them.
    Never,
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

    /// The confirmations to write once each node of `looks` was compared with its code while what there was to see hashed to its hash there. Its tied items are confirmed too where it and its code still stand so. None where nothing changes.
    ///
    /// # Errors
    /// The confirmations or a file a row names does not read.
    pub fn looked_at(
        &self,
        looks: &BTreeMap<NodeKey, ShortHash>,
    ) -> Result<Option<ConfirmedTable>, Unreadable> {
        let compared = self.compared()?;
        let mut table = compared.table.clone();
        let stand: BTreeSet<NodeKey> = (looks.iter())
            .filter(|(node, seen)| compared.seen(**node) == Some(**seen))
            .map(|(node, _)| *node)
            .collect();
        for (of, tied) in self.tied_items(self.ties_at()?) {
            if let Tied::Stands(standing) = tied
                && stand.contains(&of.node)
            {
                table.record(of, standing.hash);
            }
        }
        for (node, seen) in looks {
            table.look(*node, *seen);
        }
        table.retain_tied(self.ties);
        table.retain_nodes(self.design().tied_nodes());
        Ok((table != compared.table).then_some(table))
    }
}

/// What there is to see of one node and its code.
struct ShownWithCode {
    /// The fingerprint of the node and of each node inside it but those tied themselves.
    texts: BTreeMap<NodeKey, ShortHash>,
    /// The same as lines, in the order the node holds them.
    written: String,
    /// Each row that ties the node to code, with the hash of that code.
    rows: String,
}

impl ShownWithCode {
    fn hash(&self) -> ShortHash {
        ShortHash::wide(&format!("{}{}", self.written, self.rows))
    }
}

impl Compared<'_> {
    /// Whether a row ties `node` itself to the code that carries or tests it.
    fn is_tied(&self, node: NodeKey) -> bool {
        self.ties.fold(node).is_some()
    }

    /// The hash of all that someone sees who compares `node` with its code: its text, that of each node inside it but those tied themselves, and each row that ties it to code, with the hash of that code. A row that only places the node says where new code of it goes, so it shows nothing. None for a node the design lacks, or one with a row whose code is gone.
    #[must_use]
    pub fn seen(&self, node: NodeKey) -> Option<ShortHash> {
        Some(self.shown(node)?.hash())
    }

    /// The hash [`Compared::seen`] gives now of each node someone had compared with its code as both stood in `was`, where all that left what there is to see since is parts of the node that got a tie of their own. `looks` holds the hash of each node somebody compared since, over `was` too.
    #[must_use]
    pub fn still_compared(
        &self,
        was: &Compared<'_>,
        looks: &BTreeMap<NodeKey, ShortHash>,
    ) -> BTreeMap<NodeKey, ShortHash> {
        let still = |node: NodeKey| {
            let looked = (looks.get(&node).copied()).or_else(|| was.table.looked(node))?;
            let before = was.shown(node).filter(|shown| shown.hash() == looked)?;
            let now = self.shown_as_before((node, &before), &before.texts, node)?;
            let has_let_go = before.texts.len() > now.texts.len() && before.rows == now.rows;
            has_let_go.then(|| (node, now.hash()))
        };
        (was.nodes.keys().copied()).filter_map(still).collect()
    }

    /// The nodes of `looks`, which one worker compared over `was`, each as that worker left it. Where a node says what it said, the worker judged which code carries it, so the node is taken with the rows it has now, and so is each part of it with rows of its own. Any other node keeps its hash, which leaves it due.
    #[must_use]
    pub fn left_by(
        &self,
        was: &Compared<'_>,
        looks: &BTreeMap<NodeKey, ShortHash>,
    ) -> BTreeMap<NodeKey, ShortHash> {
        let shown: Vec<(NodeKey, ShownWithCode)> = (looks.iter())
            .filter_map(|(node, looked)| Some((*node, was.shown(*node)?, looked)))
            .filter(|(_, shown, looked)| shown.hash() == **looked)
            .map(|(node, shown, _)| (node, shown))
            .collect();
        let read: BTreeMap<NodeKey, ShortHash> = (shown.iter())
            .flat_map(|(_, shown)| shown.texts.iter().map(|(at, text)| (*at, *text)))
            .collect();
        let mut left = looks.clone();
        for (node, before) in &shown {
            // A part that came from another node says something of this one that nobody read.
            let read: BTreeMap<NodeKey, ShortHash> = (read.iter())
                .filter(|(at, _)| was.is_within(**at, *node))
                .map(|(at, text)| (*at, *text))
                .collect();
            let judged = (before.texts.keys()).filter(|part| *part == node || self.is_tied(**part));
            left.extend(judged.filter_map(|part| {
                let now = self.shown_as_before((*node, before), &read, *part)?;
                Some((*part, now.hash()))
            }));
        }
        left
    }

    /// Whether `at` is `node` or a part of it.
    fn is_within(&self, at: NodeKey, node: NodeKey) -> bool {
        let within = |at: &NodeKey| self.nodes.get(at).and_then(|at| at.within);
        std::iter::successors(Some(at), within).any(|at| at == node)
    }

    /// What someone sees who compares `part`, which is `node` or a part of it, with its code, where each text `before` shows of `node` stands in it as it did, and `part` says nothing that `read` does not hold.
    fn shown_as_before(
        &self,
        (node, before): (NodeKey, &ShownWithCode),
        read: &BTreeMap<NodeKey, ShortHash>,
        part: NodeKey,
    ) -> Option<ShownWithCode> {
        let stands = |(at, text): (&NodeKey, &ShortHash)| {
            (self.nodes.get(at)).is_some_and(|held| held.fingerprint == *text)
                && self.is_within(*at, node)
        };
        let now = self.shown(part)?;
        let is_known = (now.texts.iter()).all(|(at, text)| read.get(at) == Some(text));
        (is_known && before.texts.iter().all(stands)).then_some(now)
    }

    /// What someone sees who compares `node` with its code, as [`Compared::seen`] says.
    fn shown(&self, node: NodeKey) -> Option<ShownWithCode> {
        let mut texts = BTreeMap::new();
        let mut written = String::new();
        let mut todo = vec![node];
        while let Some(at) = todo.pop() {
            let text = self.nodes.get(&at)?.fingerprint;
            let _ = writeln!(written, "{} {}", at.word(), text.word());
            texts.insert(at, text);
            let inside = self.inside.get(&at).into_iter().flatten();
            todo.extend(inside.filter(|node| !self.is_tied(**node)));
        }
        let mut seen = String::new();
        for row in self.ties.of_node(node) {
            if !TieRole::TIED.contains(&row.tie().role()) {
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
        Some(ShownWithCode {
            texts,
            written,
            rows: seen,
        })
    }

    /// The hash of all that someone sees who reads `nodes` with their code, each as [`Compared::seen`] gives it.
    #[must_use]
    pub fn seen_together(&self, nodes: impl IntoIterator<Item = NodeKey>) -> ShortHash {
        let mut seen = String::new();
        for node in nodes {
            let _ = write!(seen, "{}", node.word());
            if let Some(hash) = self.seen(node) {
                let _ = write!(seen, " {}", hash.word());
            }
            seen.push('\n');
        }
        ShortHash::wide(&seen)
    }

    /// Whether a worker wrote the design of `deliverable` again, or found nothing to write.
    #[must_use]
    pub fn reworked(&self, deliverable: NodeKey) -> bool {
        self.table.looked(deliverable).is_some()
    }

    /// The nodes of `looks` that somebody had compared as they stood in `was` and that show the same again, each with the hash of it: a worker gave them back their earlier words, which nobody need compare twice.
    #[must_use]
    pub fn compared_again(
        &self,
        was: &Compared<'_>,
        looks: &BTreeMap<NodeKey, ShortHash>,
    ) -> BTreeMap<NodeKey, ShortHash> {
        let again = |node: NodeKey| {
            let seen = was.seen(node)?;
            let stands = was.table.looked(node) == Some(seen) && self.seen(node) == Some(seen);
            stands.then_some((node, seen))
        };
        (looks.keys().copied()).filter_map(again).collect()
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

    /// Why `node` is due a comparison with the code a row ties it to, with the hash of what is there to see: none where someone compared both as they stand, no row ties the node itself, or its code is gone.
    #[must_use]
    pub fn due(&self, node: NodeKey) -> Option<(Due, ShortHash)> {
        if !self.is_tied(node) {
            return None;
        }
        let seen = self.seen(node)?;
        match self.table.looked(node) {
            Some(looked) if looked == seen => None,
            Some(_) => Some((Due::Changed, seen)),
            None => Some((Due::Never, seen)),
        }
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
            .filter(|node| self.lags(**node) && self.settles(**node))
            .filter_map(|node| Some((*node, self.ties.fold(*node)?)))
            .collect()
    }

    /// Whether what `node` says changed since a row that ties it to code was stamped.
    fn lags(&self, node: NodeKey) -> bool {
        self.ties.of_node(node).any(|row| row.lags())
    }

    /// Each node with a tie that nobody compared with its code since one of the two changed: since someone last compared them, or else since a host stamped a row.
    fn to_compare(&self) -> impl Iterator<Item = NodeKey> {
        (self.nodes.keys().copied()).filter(|node| match self.due(*node) {
            Some((Due::Changed, _)) => true,
            Some((Due::Never, _)) => self.lags(*node),
            None => false,
        })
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
    /// They name no node or code file, or the file of nodes does not read.
    fn confirm_scope(&self, words: &ConfirmArgs) -> Result<ConfirmScope, ProjectError> {
        let ConfirmArgs {
            node,
            file,
            item,
            all,
            from,
        } = words;
        if let Some(from) = from {
            let lines = rows_text(from)?;
            let named = (lines.lines().zip(1..))
                .filter(|(line, _)| !line.trim().is_empty())
                .map(|(line, number)| (number, self.listed(line)))
                .collect();
            return Ok(ConfirmScope::Listed(named));
        }
        Ok(match (node, all) {
            (Some(node), false) => {
                ConfirmScope::Node(self.node_ties(node, file.as_ref(), item.as_ref())?)
            }
            (None, true) if file.is_none() && item.is_none() => ConfirmScope::All,
            (None, false) => ConfirmScope::Unsaid,
            _ => ConfirmScope::Both,
        })
    }

    fn node_ties(
        &self,
        node: &NodeName,
        file: Option<&NamedCodeFile>,
        item: Option<&Cell>,
    ) -> Result<NodeTies, ProjectError> {
        Ok(NodeTies {
            node: self.key(node)?,
            file: file.map(|file| self.file_at(file)).transpose()?,
            item: item.cloned(),
        })
    }

    /// The ties a line of a list names: a node, an optional file and an optional item, split by tabs.
    fn listed(&self, line: &str) -> Result<NodeTies, BadRow> {
        let cells: Vec<&str> = line.split('\t').map(str::trim).collect();
        let (node, file, item) = match cells.as_slice() {
            [node] => (node, None, None),
            [node, file] => (node, Some(file), None),
            [node, file, item] => (node, Some(file), Some(item)),
            _ => return Err(BadRow::Listed),
        };
        let node = node.parse().map_err(BadRow::Word)?;
        let file = file.map(|file| file.parse()).transpose();
        let item = item.map(|item| item.parse()).transpose();
        self.node_ties(
            &node,
            file.map_err(BadRow::Word)?.as_ref(),
            item.map_err(BadRow::Word)?.as_ref(),
        )
        .map_err(BadRow::Named)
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
        for (node, seen) in self.still_compared_over(ties)? {
            after.look(node, seen);
        }
        after.retain_tied(ties);
        after.retain_nodes(self.design().tied_nodes());
        Ok((after != before).then_some(after))
    }

    /// The nodes that stay compared, by [`Compared::still_compared`], once the ties become `ties`.
    fn still_compared_over(
        &self,
        ties: &TiesTable,
    ) -> Result<BTreeMap<NodeKey, ShortHash>, ProjectError> {
        let nodes = self.design().tied_nodes();
        let within = |node: &NodeKey| nodes.get(node).and_then(|node| node.within);
        let around: BTreeSet<NodeKey> = (TiesEdit::between(self.ties, ties).written())
            .filter_map(Tie::node)
            .flat_map(|node| std::iter::successors(within(&node), within))
            .collect();
        if around.is_empty() {
            return Ok(BTreeMap::new());
        }
        let over = |ties: &TiesTable| {
            let asked = |tie: &Tie, _: Option<&RepoPath>| {
                tie.node().is_some_and(|node| around.contains(&node))
            };
            let read = TiesAt::read_where(self.tied_over(ties), asked)?;
            self.compared_by(AskedTies::Alone(Box::new(read)))
        };
        Ok(over(ties)?.still_compared(&over(self.ties)?, &BTreeMap::new()))
    }

    /// Records the present hash of each tied item `words` name, and for each node named whole that someone compared it with its code, with the table to write. A list is recorded all or none.
    ///
    /// # Errors
    /// The words name no node or code file, or the file of nodes, the confirmations or a file a row names does not read.
    pub(crate) fn confirm(
        &self,
        words: &ConfirmArgs,
    ) -> Result<Result<(Confirmed, ConfirmedTable), TieRefused>, ProjectError> {
        let scope = self.confirm_scope(words)?;
        let refused = |why| Ok(Err(TieRefused::Unrecorded(why)));
        let mut table = self.confirmed()?;
        table.retain_tied(self.ties);
        table.retain_nodes(self.design().tied_nodes());
        let ties = match &scope {
            ConfirmScope::Node(asked) => self.ties_of(asked.node)?,
            _ => AskedTies::Among(self.ties_at()?),
        };
        let items = self.tied_items(&ties);
        let compared = self.compared_by(ties)?;
        let mut record =
            |asked: Option<&NodeTies>| self.record(&items, &compared, asked, &mut table);
        let recorded = match scope {
            ConfirmScope::All => record(None),
            ConfirmScope::Node(asked) => record(Some(&asked)),
            ConfirmScope::Listed(lines) if lines.is_empty() => return Ok(Err(TieRefused::NoRows)),
            ConfirmScope::Listed(lines) => {
                let mut all = Confirmed::default();
                let mut bad = Vec::new();
                for (line, named) in lines {
                    let done = named.and_then(|asked| match record(Some(&asked)) {
                        Err(NotRecorded::Already) => Ok(Confirmed {
                            already: vec![self.design().shown(asked.node).to_string()],
                            ..Confirmed::default()
                        }),
                        done => done.map_err(BadRow::Unrecorded),
                    });
                    match done {
                        Ok(done) => all.add(done),
                        Err(why) => bad.push((line, why)),
                    }
                }
                if !bad.is_empty() {
                    return Ok(Err(TieRefused::Lines(bad)));
                }
                if all.recorded.is_empty() && all.compared.is_empty() {
                    return refused(NotRecorded::Already);
                }
                Ok(all)
            }
            ConfirmScope::Unsaid => return refused(NotRecorded::Unsaid),
            ConfirmScope::Both => return refused(NotRecorded::Both),
        };
        match recorded {
            Ok(confirmed) => Ok(Ok((confirmed, table))),
            Err(why) => refused(why),
        }
    }

    /// Records in `table` what `asked` names of `items`, or every one of them where none is given, and gives what it recorded.
    fn record(
        &self,
        items: &BTreeMap<TiedItem, Tied>,
        compared: &Compared<'_>,
        asked: Option<&NodeTies>,
        table: &mut ConfirmedTable,
    ) -> Result<Confirmed, NotRecorded> {
        let mut confirmed = Confirmed::default();
        let mut found = 0;
        for (of, standing) in items {
            if asked.is_some_and(|asked| !asked.holds(of)) {
                continue;
            }
            found += 1;
            let named = || NamedItem {
                node: self.design().shown(of.node).to_string(),
                file: self.shown_file(&of.file),
                item: of.item.clone(),
            };
            match standing {
                Tied::Gone | Tied::LeftOut => confirmed.gone.push(named()),
                Tied::Stands(standing) if table.get(of) == Some(standing.hash) => {}
                Tied::Stands(standing) => {
                    table.record(of.clone(), standing.hash);
                    confirmed.recorded.push(named());
                }
            }
        }
        // A node named whole says that someone compared it, and no other scope does.
        let whole = asked.and_then(NodeTies::whole);
        if let Some(node) = whole
            && let Some(seen) = compared.seen(node)
            && table.looked(node) != Some(seen)
        {
            table.look(node, seen);
            confirmed
                .compared
                .push(self.design().shown(node).to_string());
        }
        if !confirmed.recorded.is_empty() || !confirmed.compared.is_empty() {
            Ok(confirmed)
        } else if found == 0 && whole.is_none() {
            Err(NotRecorded::NoTie)
        } else if confirmed.gone.is_empty() {
            Err(NotRecorded::Already)
        } else {
            Err(NotRecorded::Gone(confirmed.gone))
        }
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
            let checked = design.check(Vec::new());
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

    /// Each node that nobody compared with its code since one of the two changed, or with a tied item that changed since its tie was confirmed or is gone, most rested-on first; or why it compares nothing of a deliverable.
    ///
    /// # Errors
    /// The confirmations or a file a row names does not read.
    pub(crate) fn stale(&self) -> Result<Result<Stale, Uncompared>, ProjectError> {
        if let Some(why) = self.uncompared()? {
            return Ok(Err(why));
        }
        let mut looked = self.looked()?;
        let compared = self.compared()?;
        let to_compare: BTreeSet<NodeKey> = compared.to_compare().collect();
        for node in &to_compare {
            looked.nodes.entry(*node).or_default();
        }
        let design = self.design();
        let mut nodes: Vec<StaleNode> = (looked.nodes.into_iter())
            .map(|(node, ToLook { changed, gone })| {
                let rules = self.rules_resting_on(node);
                StaleNode {
                    node: design.shown(node).to_string(),
                    uncompared: to_compare.contains(&node),
                    starts_work: to_compare.contains(&node) && compared.lags(node),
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
