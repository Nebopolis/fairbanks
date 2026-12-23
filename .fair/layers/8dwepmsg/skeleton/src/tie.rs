use std::collections::{BTreeMap, btree_map};
use std::fmt::{self, Write as _};
use std::num::NonZeroU32;

use fair_base::{
    Cell, ConflictMarker, NodeKey, RowKey, SaidPhrase, ShortHash, Spelled, Variants, Word,
};

use crate::at::{CodeAt, FileAt};
use crate::declared::{Unread, Unresolved};
use crate::role::{CodeRole, Place, RoleKind, TieRole};
use crate::ties::TiesTable;

const TIES_HEADER: &str = "# fair-ties 2";
const PRIOR_HEADER: &str = "# fair-ties 1";
pub(crate) fn accepted_headers() -> String {
    todo!()
}

const HEADER_PREFIX: &str = "# fair-ties ";

/// Who recorded a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Variants)]
#[variants(spelled(what = "recorder"))]
pub enum Recorder {
    /// The host recorded the row.
    Host,
    /// A worker recorded the row.
    Worker,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
enum UnreadNamesKind {
    Untagged,
    Bracket,
}

/// A test row's reason starts with no recognized tag, or its statement bracket does not close or is empty.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub struct UnreadNames(UnreadNamesKind);

impl fmt::Display for UnreadNames {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

/// Why a test row exists, as the first word of its reason.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TestReason {
    /// The tag `corner_case`.
    CornerCase,
    /// The tag `decision`.
    Decision,
    /// The tag `relied_on`.
    ReliedOn,
}

impl TestReason {
    /// Returns the tag the reason is written with: `corner_case`, `decision` or `relied_on`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        todo!()
    }

    /// Reads the tag at the start of `raw` after trimming, up to the first `:` or `' '`.
    ///
    /// Matches ASCII case-insensitively and accepts `-` in place of `_`. Returns `None` for an unknown tag.
    #[must_use]
    pub fn parse(raw: &str) -> Option<TestReason> {
        todo!()
    }
}

fn after_reason_tag(raw: &str) -> &str {
    todo!()
}

fn parse_statement_names(raw: &str) -> Result<Vec<&str>, UnreadNames> {
    todo!()
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum LinkShape {
    Code { role: CodeRole, at: CodeAt },
    Page { page: NodeKey, heading: Cell },
    Verifies { at: CodeAt },
    NoCode { deliverable: Option<NodeKey> },
}

impl LinkShape {
    pub(crate) fn role(&self) -> TieRole {
        todo!()
    }
}

/// What a node's row ties it to: code, a page heading, verifying code, or nothing.
///
/// The `Display` text is the row's role and target.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, SaidPhrase)]
pub struct Link(LinkShape);

impl Link {
    /// Returns the link's role.
    #[must_use]
    pub fn role(&self) -> TieRole {
        todo!()
    }

    /// Returns whether the link's code carries or places its node.
    #[must_use]
    pub fn holds_node(&self) -> bool {
        todo!()
    }

    pub(crate) fn shape(&self) -> &LinkShape {
        todo!()
    }
}

fn write_code_at(f: &mut fmt::Formatter<'_>, at: &CodeAt) -> fmt::Result {
    todo!()
}

impl fmt::Display for Link {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

/// The hashes a row saved when it was last settled: its node's fold hash and its code hash.
///
/// The text form is the two hashes joined by a dot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Spelled)]
#[spelled(sep = ".", what = "stamp")]
pub struct Stamp {
    node: ShortHash,
    item: ShortHash,
}

impl Stamp {
    pub(crate) fn new(node: ShortHash, item: ShortHash) -> Stamp {
        todo!()
    }

    pub(crate) fn node(self) -> ShortHash {
        todo!()
    }

    pub(crate) fn item(self) -> ShortHash {
        todo!()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LinkFaultKind {
    Target,
    Shape,
}

/// The reason a role, node, target and item make no tie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LinkFault(LinkFaultKind);

fair_base::error!(LinkFault(LinkFaultKind): fair_base::Cited {
    LinkFaultKind::Target => [
        "its target's place does not fit its role: a file's path for code, a heading for a page",
    ],
    LinkFaultKind::Shape => [
        "its role does not take its target and item: a page names a heading and no item, none names a deliverable with no place and no item, and a row of no node names an item it carries nothing of",
    ],
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum TieHolder {
    Nothing { file: FileAt, item: Cell },
    Node { key: NodeKey, link: Link },
}

/// One tie: a design node tied to code, to a page heading, to verifying code, or to nothing, with who recorded it and why.
///
/// A row with no node holds a file item that no node ties.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Tie {
    holder: TieHolder,
    recorder: Recorder,
    reason: Option<Cell>,
}

impl Tie {
    fn of_node(node: NodeKey, shape: LinkShape, recorder: Recorder, reason: Option<Cell>) -> Tie {
        todo!()
    }

    /// Returns a tie of `node` to `at`, in a code `role`.
    #[must_use]
    pub fn code(
        node: NodeKey,
        role: CodeRole,
        at: CodeAt,
        recorder: Recorder,
        reason: Option<Cell>,
    ) -> Tie {
        todo!()
    }

    /// Returns a tie of `node` to a file that verifies it.
    ///
    /// Resolution checks only that the file exists and ignores any item in `at`.
    #[must_use]
    pub fn verifies(node: NodeKey, at: CodeAt, recorder: Recorder, reason: Option<Cell>) -> Tie {
        todo!()
    }

    pub(crate) fn page(node: NodeKey, page: NodeKey, heading: Cell) -> Tie {
        todo!()
    }

    /// Builds a tie from the cells of a row.
    ///
    /// The role determines what `target` and `item` may hold. A code or `verifies` role requires a file target. A `page` role requires a heading and no item. A `none` role with a node accepts at most a deliverable and no item. A row with no node requires the `none` role, a file target, and an item.
    ///
    /// # Errors
    ///
    /// Returns a [`LinkFault`] when the cells fit no tie.
    pub fn of(
        node: Option<NodeKey>,
        role: TieRole,
        target: Option<(NodeKey, Option<Place>)>,
        item: Option<Cell>,
        recorder: Recorder,
        reason: Option<Cell>,
    ) -> Result<Tie, LinkFault> {
        todo!()
    }

    /// Returns the tied node, or `None` for a row with no node.
    #[must_use]
    pub fn node(&self) -> Option<NodeKey> {
        todo!()
    }

    /// Returns the tie's role.
    #[must_use]
    pub fn role(&self) -> TieRole {
        todo!()
    }

    fn code_at(&self) -> Option<&CodeAt> {
        todo!()
    }

    /// Returns the tied file, or `None` for a tie with no file.
    #[must_use]
    pub fn file(&self) -> Option<&FileAt> {
        todo!()
    }

    /// Returns the tied item, or `None` when the tie names the whole file or has no file.
    #[must_use]
    pub fn item(&self) -> Option<&Cell> {
        todo!()
    }

    /// Returns the node and its link, or `None` for a row with no node.
    #[must_use]
    pub fn node_link(&self) -> Option<(NodeKey, &Link)> {
        todo!()
    }

    /// Returns the node and item of a code row whose file is `file`, or `None` for any other row.
    #[must_use]
    pub fn node_code_at(
        &self,
        file: &fair_base::InDeliverable,
    ) -> Option<(NodeKey, Option<&Cell>)> {
        todo!()
    }

    /// Returns whether the tie targets `deliverable`.
    #[must_use]
    pub fn is_of(&self, deliverable: NodeKey) -> bool {
        todo!()
    }

    /// Returns the key that names the tie's row in findings.
    #[must_use]
    pub fn row_key(&self) -> RowKey {
        todo!()
    }

    /// Returns who recorded the tie.
    #[must_use]
    pub fn recorder(&self) -> Recorder {
        todo!()
    }

    /// Returns the reason the row was recorded with, if any.
    #[must_use]
    pub fn reason(&self) -> Option<&Cell> {
        todo!()
    }

    /// Returns the tag of a test row's reason, or `None` for a row that does not test or has no known tag.
    #[must_use]
    pub fn test_reason(&self) -> Option<TestReason> {
        todo!()
    }

    /// Returns the statement names in the brackets of a test row's reason.
    ///
    /// Returns an empty list for a non-test row, or for a tagged test reason that does not open `[` after the tag and any separating colons or whitespace.
    ///
    /// # Errors
    ///
    /// Returns [`UnreadNames`] when a test row has no recognized reason tag, or when its bracket is empty or does not close.
    pub fn test_statements(&self) -> Result<Vec<&str>, UnreadNames> {
        todo!()
    }

    pub(crate) fn holds_alike(&self, other: &Tie) -> bool {
        todo!()
    }

    pub(crate) fn key(&self) -> TieKey {
        todo!()
    }

    pub(crate) fn holder(&self) -> &TieHolder {
        todo!()
    }

    pub(crate) fn deliverable(&self) -> Option<NodeKey> {
        todo!()
    }

    pub(crate) fn page_heading(&self) -> Option<(NodeKey, &Cell)> {
        todo!()
    }

    pub(crate) fn moved(&self, file: FileAt, item: Option<Cell>) -> Option<Tie> {
        todo!()
    }

    pub(crate) fn with_page_heading(&self, heading: Cell) -> Option<Tie> {
        todo!()
    }

    pub(crate) fn is_stamped(&self) -> bool {
        todo!()
    }
}

impl Word for Tie {
    fn word(&self) -> impl fmt::Display + '_ {
        todo!()
    }
}

impl fmt::Display for Tie {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

fair_base::typed_text!(Tie);

/// A set of tie rows that can be read by node and by page.
pub trait TieRows {
    /// Returns every tie.
    fn rows(&self) -> impl Iterator<Item = &Tie>;

    /// Returns the ties of `node` with their links.
    fn of_node(&self, node: NodeKey) -> impl Iterator<Item = (&Tie, &Link)>;

    /// Returns each node tied to `page` with the heading it is tied under.
    fn pages_of(&self, page: NodeKey) -> impl Iterator<Item = (NodeKey, &Cell)>;
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum TieKey {
    Nothing {
        file: FileAt,
        item: Cell,
    },
    Node {
        node: NodeKey,
        // `None` is only built by `first_of` as an inclusive lower bound for one node's keys.
        shape: Option<LinkShape>,
    },
}

impl TieKey {
    pub(crate) fn first_of(node: NodeKey) -> TieKey {
        todo!()
    }

    pub(crate) fn node(&self) -> Option<NodeKey> {
        todo!()
    }

    pub(crate) fn node_role(&self) -> Option<(NodeKey, TieRole)> {
        todo!()
    }
}

fn write_nothing_key(f: &mut fmt::Formatter<'_>, file: &FileAt, item: &Cell) -> fmt::Result {
    todo!()
}

fn write_shape_key(
    f: &mut fmt::Formatter<'_>,
    node: NodeKey,
    shape: Option<&LinkShape>,
) -> fmt::Result {
    todo!()
}

impl Word for TieKey {
    fn word(&self) -> impl fmt::Display + '_ {
        todo!()
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Row {
    pub(crate) tie: Tie,
    pub(crate) stamp: Option<Stamp>,
    pub(crate) line: Option<NonZeroU32>,
}

impl PartialEq for Row {
    fn eq(&self, other: &Row) -> bool {
        todo!()
    }
}

impl Eq for Row {}

impl Row {
    pub(crate) fn unlined(&self) -> Row {
        todo!()
    }
}

impl Word for Row {
    fn word(&self) -> impl fmt::Display + '_ {
        todo!()
    }
}

fn write_tie_key(f: &mut fmt::Formatter<'_>, tie: &Tie) -> fmt::Result {
    todo!()
}

fn row_line_text(tie: &Tie, stamp: Option<Stamp>) -> impl fmt::Display + '_ {
    todo!()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RowFault {
    Cells,
    Stamp,
    Role,
    Node,
    Target,
    Link(LinkFault),
    Recorder,
    Repeated,
}

fair_base::error!(RowFault: fair_base::Cited {
    RowFault::Cells => [
        "the row does not read: a row has four to seven cells: id, target, item, role, recorder, stamp and reason",
    ],
    RowFault::Stamp => [
        "the row does not read: its stamp is neither empty nor two short hashes, NODE.ITEM",
    ],
    RowFault::Role => ["the row does not read: its role is no role"],
    RowFault::Node => [
        "the row does not read: its id is no key: eight characters of lower-case Crockford base32, or . for no node",
    ],
    RowFault::Target => [
        "the row does not read: its target is no deliverable's key and place, KEY:PLACE: a file's path for code, a heading for a page; or for no code the deliverable's key alone",
    ],
    RowFault::Link(fault) => ["the row does not read: ", source(fault)],
    RowFault::Recorder => ["the row does not read: its recorder is neither host nor worker"],
    RowFault::Repeated => ["the row does not read: an earlier row states the same link"],
});

#[derive(Clone, Debug)]
pub(crate) struct UnreadRow {
    pub(crate) line: NonZeroU32,
    pub(crate) text: String,
    pub(crate) why: RowFault,
    pub(crate) after: Option<TieKey>,
}

impl PartialEq for UnreadRow {
    fn eq(&self, other: &UnreadRow) -> bool {
        todo!()
    }
}

impl Eq for UnreadRow {}

fn line_no(index: usize) -> NonZeroU32 {
    todo!()
}

fn optional_cell(text: &str) -> Result<Option<Cell>, RowFault> {
    todo!()
}

fn row_target(role: TieRole, text: &str) -> Result<Option<(NodeKey, Option<Place>)>, RowFault> {
    todo!()
}

fn parse_row(text: &str, line: NonZeroU32) -> Result<Row, RowFault> {
    todo!()
}

pub(crate) fn parse_ties(raw: &str) -> Result<TiesTable, Unresolved> {
    todo!()
}

pub(crate) fn write_with_header(write_body: impl FnOnce(&mut String)) -> String {
    todo!()
}

pub(crate) fn write_interleaved<'k, W: FnOnce(&mut String)>(
    out: &mut String,
    unread: &[UnreadRow],
    pieces: impl IntoIterator<Item = (&'k TieKey, W)>,
) {
    todo!()
}

pub(crate) fn table_text<'r>(
    rows: impl IntoIterator<Item = (&'r TieKey, &'r Row)>,
    unread: &[UnreadRow],
) -> String {
    todo!()
}
