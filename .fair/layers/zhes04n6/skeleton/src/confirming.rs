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
use fair_ties::{CodeRole, ConfirmedTable, FileAt, Tie, TieRole, TiedItem, TiesAt, TiesTable};
use serde::{Deserialize, Serialize};

use crate::ties::AskedTies;
use crate::tying::{BadRow, rows_text};
use crate::{NamedCodeFile, ProjectAt, ProjectError, TieRefused};

/// The file of the confirmations, beside the ties table.
pub(crate) fn confirmed_path() -> RepoPath {
    todo!()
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
        todo!()
    }

    fn holds(&self, of: &TiedItem) -> bool {
        todo!()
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
        todo!()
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
        todo!()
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
        todo!()
    }
}

impl fmt::Display for Confirmed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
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
        todo!()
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
        todo!()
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
        todo!()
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
        todo!()
    }
}

pub(crate) fn counted(count: usize, of: &str) -> String {
    todo!()
}

/// How many rules rest on `on`, in words.
fn resting(rules: usize, on: &str) -> String {
    todo!()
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
        todo!()
    }

    /// [`ProjectAt::compared`] of the nodes whose rows `ties` holds.
    fn compared_by(&self, ties: AskedTies<'a>) -> Result<Compared<'a>, Unreadable> {
        todo!()
    }
}

impl Compared<'_> {
    /// Whether a row ties `node` itself to the code that carries or tests it.
    fn is_tied(&self, node: NodeKey) -> bool {
        todo!()
    }

    /// The hash of all that someone sees who compares `node` with its code: its text, that of each node inside it but those tied themselves, and each row that ties it to code, with the hash of that code. None for a node the design lacks, or one with a row whose code is gone.
    #[must_use]
    pub fn seen(&self, node: NodeKey) -> Option<ShortHash> {
        todo!()
    }

    /// Whether someone compared what `node` says now with its code as it stands: it, or the nearest node it is part of that has a tie, or one between.
    #[must_use]
    pub fn settles(&self, node: NodeKey) -> bool {
        todo!()
    }

    /// `node`, then each node that one is part of, up to the first that has a tie.
    fn up_to_tied(&self, node: NodeKey) -> impl Iterator<Item = NodeKey> {
        todo!()
    }

    /// Whether a row ties `node`, or a node it is part of, to code.
    pub(crate) fn has_code(&self, node: NodeKey) -> bool {
        todo!()
    }

    /// The fold of each node someone compared with its code as both are now while a row's stamp does not show it.
    #[must_use]
    pub fn unstamped(&self) -> BTreeMap<NodeKey, ShortHash> {
        todo!()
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
        todo!()
    }

    fn node_ties(
        &self,
        node: &NodeName,
        file: Option<&NamedCodeFile>,
        item: Option<&Cell>,
    ) -> Result<NodeTies, ProjectError> {
        todo!()
    }

    /// The ties a line of a list names: a node, an optional file and an optional item, split by tabs.
    fn listed(&self, line: &str) -> Result<NodeTies, BadRow> {
        todo!()
    }

    /// The confirmations this revision holds, empty where it holds none.
    ///
    /// # Errors
    /// Their file is there and does not read.
    pub(crate) fn confirmed(&self) -> Result<ConfirmedTable, Unreadable> {
        todo!()
    }

    /// What the code holds of each item a code row of `ties` ties a node to.
    pub(crate) fn tied_items(&self, ties: &TiesAt) -> BTreeMap<TiedItem, Tied> {
        todo!()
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
        todo!()
    }

    /// Records the present hash of each tied item `words` name, and for each node named whole that someone compared it with its code, with the table to write. A list is recorded all or none.
    ///
    /// # Errors
    /// The words name no node or code file, or the file of nodes, the confirmations or a file a row names does not read.
    pub(crate) fn confirm(
        &self,
        words: &ConfirmArgs,
    ) -> Result<Result<(Confirmed, ConfirmedTable), TieRefused>, ProjectError> {
        todo!()
    }

    /// Records in `table` what `asked` names of `items`, or every one of them where none is given, and gives what it recorded.
    fn record(
        &self,
        items: &BTreeMap<TiedItem, Tied>,
        compared: &Compared<'_>,
        asked: Option<&NodeTies>,
        table: &mut ConfirmedTable,
    ) -> Result<Confirmed, NotRecorded> {
        todo!()
    }

    fn looked(&self) -> Result<Looked, ProjectError> {
        todo!()
    }

    /// The rules that rest on `node`: each rule declared inside it, and each that `design reach` finds for a change of it or of one of those, which is each rule that is one of them, reads one or a node it is part of, through any number of steps.
    // The language keeps its walk to itself, so this repeats it over what it gives.
    fn rules_resting_on(&self, node: NodeKey) -> Vec<NodeKey> {
        todo!()
    }

    /// The findings of each deliverable `stale` cannot compare: one the design leaves out, or a code folder that is missing under rows that tie to it.
    fn uncompared(&self) -> Result<Option<Uncompared>, ProjectError> {
        todo!()
    }

    /// Each node with a tied item that changed since its tie was confirmed or is gone, most rested-on first; or why it compares nothing of a deliverable.
    ///
    /// # Errors
    /// The confirmations or a file a row names does not read.
    pub(crate) fn stale(&self) -> Result<Result<Stale, Uncompared>, ProjectError> {
        todo!()
    }

    /// A gap for each node to look at again, and one for all the ties nobody confirmed. A gap fails no check.
    pub(crate) fn confirmation_findings(
        &self,
    ) -> Result<Vec<StatedFinding<FindingCites>>, ProjectError> {
        todo!()
    }
}
