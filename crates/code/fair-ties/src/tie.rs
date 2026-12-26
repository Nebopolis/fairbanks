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
    format!("`{TIES_HEADER}` or `{PRIOR_HEADER}`")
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
        f.write_str(match self.0 {
            UnreadNamesKind::Untagged => {
                "its reason starts with no tag: start it with `corner_case`, `decision` or `relied_on`, then the ids of the statements its test exercises in brackets, as `corner_case [<id> <id>]: <why>`"
            }
            UnreadNamesKind::Bracket => {
                "its reason opens a bracket of statement ids after its tag that does not read: write `<tag> [<id> <id>]: <why>`, the ids split by spaces"
            }
        })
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
        match self {
            TestReason::CornerCase => "corner_case",
            TestReason::Decision => "decision",
            TestReason::ReliedOn => "relied_on",
        }
    }

    /// Reads the tag at the start of `raw` after trimming, up to the first `:` or `' '`.
    ///
    /// Matches ASCII case-insensitively and accepts `-` in place of `_`. Returns `None` for an unknown tag.
    #[must_use]
    pub fn parse(raw: &str) -> Option<TestReason> {
        let head = raw.trim().split([':', ' ']).next().unwrap_or("");
        if head.eq_ignore_ascii_case("corner_case") || head.eq_ignore_ascii_case("corner-case") {
            Some(TestReason::CornerCase)
        } else if head.eq_ignore_ascii_case("decision") {
            Some(TestReason::Decision)
        } else if head.eq_ignore_ascii_case("relied_on") || head.eq_ignore_ascii_case("relied-on") {
            Some(TestReason::ReliedOn)
        } else {
            None
        }
    }
}

fn after_reason_tag(raw: &str) -> &str {
    let text = raw.trim();
    let tail = text.find([':', ' ']).map_or("", |end| &text[end..]);
    tail.trim_start_matches(|c: char| c == ':' || c.is_whitespace())
}

fn parse_statement_names(raw: &str) -> Result<Vec<&str>, UnreadNames> {
    if TestReason::parse(raw).is_none() {
        return Err(UnreadNames(UnreadNamesKind::Untagged));
    }
    let Some(open) = after_reason_tag(raw).strip_prefix('[') else {
        return Ok(Vec::new());
    };
    let (inner, _) = open
        .split_once(']')
        .ok_or(UnreadNames(UnreadNamesKind::Bracket))?;
    let names: Vec<&str> = inner.split_whitespace().collect();
    if names.is_empty() {
        return Err(UnreadNames(UnreadNamesKind::Bracket));
    }
    Ok(names)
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
        match self {
            LinkShape::Code { role, .. } => TieRole::code(*role),
            LinkShape::Page { .. } => TieRole::PAGE,
            LinkShape::Verifies { .. } => TieRole::VERIFIES,
            LinkShape::NoCode { .. } => TieRole::NONE,
        }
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
        self.0.role()
    }

    /// Returns whether the link's code carries or places its node.
    #[must_use]
    pub fn holds_node(&self) -> bool {
        self.role().holds_node()
    }

    pub(crate) fn shape(&self) -> &LinkShape {
        &self.0
    }
}

fn write_code_at(f: &mut fmt::Formatter<'_>, at: &CodeAt) -> fmt::Result {
    write!(f, "{}", at.file.word())?;
    match &at.item {
        Some(item) => write!(f, " {}", item.as_str()),
        None => Ok(()),
    }
}

impl fmt::Display for Link {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            LinkShape::NoCode { .. } => f.write_str("none"),
            LinkShape::Code { role, at } => {
                write!(f, "{} ", TieRole::code(*role).word())?;
                write_code_at(f, at)
            }
            LinkShape::Verifies { at } => {
                f.write_str("verifies ")?;
                write_code_at(f, at)
            }
            LinkShape::Page { page, heading } => {
                write!(f, "page {}:{}", page.word(), heading.as_str())
            }
        }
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
        Stamp { node, item }
    }

    pub(crate) fn node(self) -> ShortHash {
        self.node
    }

    pub(crate) fn item(self) -> ShortHash {
        self.item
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
        Tie {
            holder: TieHolder::Node {
                key: node,
                link: Link(shape),
            },
            recorder,
            reason,
        }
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
        Tie::of_node(node, LinkShape::Code { role, at }, recorder, reason)
    }

    /// Returns a tie of `node` to a file that verifies it.
    ///
    /// Resolution checks only that the file exists and ignores any item in `at`.
    #[must_use]
    pub fn verifies(node: NodeKey, at: CodeAt, recorder: Recorder, reason: Option<Cell>) -> Tie {
        Tie::of_node(node, LinkShape::Verifies { at }, recorder, reason)
    }

    pub(crate) fn page(node: NodeKey, page: NodeKey, heading: Cell) -> Tie {
        Tie::of_node(
            node,
            LinkShape::Page { page, heading },
            Recorder::Host,
            None,
        )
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
        let shape = LinkFault(LinkFaultKind::Shape);
        let misplaced = LinkFault(LinkFaultKind::Target);
        let Some(key) = node else {
            return match (role == TieRole::NONE, target, item) {
                (true, Some((deliverable, Some(Place::File(path)))), Some(item)) => Ok(Tie {
                    holder: TieHolder::Nothing {
                        file: FileAt { deliverable, path },
                        item,
                    },
                    recorder,
                    reason,
                }),
                (true, _, Some(_)) => Err(misplaced),
                _ => Err(shape),
            };
        };
        let link = match role.kind() {
            RoleKind::None => match (target, item) {
                (None, None) => LinkShape::NoCode { deliverable: None },
                (Some((deliverable, None)), None) => LinkShape::NoCode {
                    deliverable: Some(deliverable),
                },
                _ => return Err(shape),
            },
            RoleKind::Page => match (target, item) {
                (Some((page, Some(Place::Heading(heading)))), None) => {
                    LinkShape::Page { page, heading }
                }
                _ => return Err(shape),
            },
            RoleKind::Code(code) => {
                let Some((deliverable, place)) = target else {
                    return Err(shape);
                };
                let Some(Place::File(path)) = place else {
                    return Err(misplaced);
                };
                LinkShape::Code {
                    role: code,
                    at: CodeAt {
                        file: FileAt { deliverable, path },
                        item,
                    },
                }
            }
            RoleKind::Verifies => {
                let Some((deliverable, place)) = target else {
                    return Err(shape);
                };
                let Some(Place::File(path)) = place else {
                    return Err(misplaced);
                };
                LinkShape::Verifies {
                    at: CodeAt {
                        file: FileAt { deliverable, path },
                        item,
                    },
                }
            }
        };
        Ok(Tie::of_node(key, link, recorder, reason))
    }

    /// Returns the tied node, or `None` for a row with no node.
    #[must_use]
    pub fn node(&self) -> Option<NodeKey> {
        match &self.holder {
            TieHolder::Node { key, .. } => Some(*key),
            TieHolder::Nothing { .. } => None,
        }
    }

    /// Returns the tie's role.
    #[must_use]
    pub fn role(&self) -> TieRole {
        match &self.holder {
            TieHolder::Node { link, .. } => link.role(),
            TieHolder::Nothing { .. } => TieRole::NONE,
        }
    }

    fn code_at(&self) -> Option<&CodeAt> {
        match &self.holder {
            TieHolder::Node { link, .. } => match &link.0 {
                LinkShape::Code { at, .. } | LinkShape::Verifies { at } => Some(at),
                LinkShape::Page { .. } | LinkShape::NoCode { .. } => None,
            },
            TieHolder::Nothing { .. } => None,
        }
    }

    /// Returns the tied file, or `None` for a tie with no file.
    #[must_use]
    pub fn file(&self) -> Option<&FileAt> {
        match &self.holder {
            TieHolder::Nothing { file, .. } => Some(file),
            TieHolder::Node { .. } => self.code_at().map(|at| &at.file),
        }
    }

    /// Returns the tied item, or `None` when the tie names the whole file or has no file.
    #[must_use]
    pub fn item(&self) -> Option<&Cell> {
        match &self.holder {
            TieHolder::Nothing { item, .. } => Some(item),
            TieHolder::Node { .. } => self.code_at().and_then(|at| at.item.as_ref()),
        }
    }

    /// Returns the node and its link, or `None` for a row with no node.
    #[must_use]
    pub fn node_link(&self) -> Option<(NodeKey, &Link)> {
        match &self.holder {
            TieHolder::Node { key, link } => Some((*key, link)),
            TieHolder::Nothing { .. } => None,
        }
    }

    /// Returns the node and item of a code row whose file is `file`, or `None` for any other row.
    #[must_use]
    pub fn node_code_at(
        &self,
        file: &fair_base::InDeliverable,
    ) -> Option<(NodeKey, Option<&Cell>)> {
        match &self.holder {
            TieHolder::Node {
                key,
                link: Link(LinkShape::Code { at, .. }),
            } if at.file.path == *file => Some((*key, at.item.as_ref())),
            _ => None,
        }
    }

    /// Returns whether the tie targets `deliverable`.
    #[must_use]
    pub fn is_of(&self, deliverable: NodeKey) -> bool {
        self.deliverable() == Some(deliverable)
    }

    /// Returns the key that names the tie's row in findings.
    #[must_use]
    pub fn row_key(&self) -> RowKey {
        RowKey::of(&self.key())
    }

    /// Returns who recorded the tie.
    #[must_use]
    pub fn recorder(&self) -> Recorder {
        self.recorder
    }

    /// Returns the reason the row was recorded with, if any.
    #[must_use]
    pub fn reason(&self) -> Option<&Cell> {
        self.reason.as_ref()
    }

    /// Whether this tie gives a reason that `held` does not.
    pub(crate) fn says_more_than(&self, held: &Tie) -> bool {
        self.reason.is_some() && self.reason != held.reason
    }

    /// Returns the tag of a test row's reason, or `None` for a row that does not test or has no known tag.
    #[must_use]
    pub fn test_reason(&self) -> Option<TestReason> {
        let reason = self.reason.as_ref().filter(|_| self.role().tests())?;
        TestReason::parse(reason.as_str())
    }

    /// Returns the statement names in the brackets of a test row's reason.
    ///
    /// Returns an empty list for a non-test row, or for a tagged test reason that does not open `[` after the tag and any separating colons or whitespace.
    ///
    /// # Errors
    ///
    /// Returns [`UnreadNames`] when a test row has no recognized reason tag, or when its bracket is empty or does not close.
    pub fn test_statements(&self) -> Result<Vec<&str>, UnreadNames> {
        if !self.role().tests() {
            return Ok(Vec::new());
        }
        parse_statement_names(self.reason.as_ref().map_or("", Cell::as_str))
    }

    pub(crate) fn holds_alike(&self, other: &Tie) -> bool {
        self.holder == other.holder
    }

    pub(crate) fn key(&self) -> TieKey {
        match &self.holder {
            TieHolder::Nothing { file, item } => TieKey::Nothing {
                file: file.clone(),
                item: item.clone(),
            },
            TieHolder::Node { key, link } => TieKey::Node {
                node: *key,
                shape: Some(link.0.clone()),
            },
        }
    }

    pub(crate) fn holder(&self) -> &TieHolder {
        &self.holder
    }

    pub(crate) fn deliverable(&self) -> Option<NodeKey> {
        match &self.holder {
            TieHolder::Nothing { file, .. } => Some(file.deliverable),
            TieHolder::Node { link, .. } => match &link.0 {
                LinkShape::Page { page, .. } => Some(*page),
                LinkShape::NoCode { deliverable } => *deliverable,
                LinkShape::Code { at, .. } | LinkShape::Verifies { at } => {
                    Some(at.file.deliverable)
                }
            },
        }
    }

    pub(crate) fn page_heading(&self) -> Option<(NodeKey, &Cell)> {
        match &self.holder {
            TieHolder::Node {
                link: Link(LinkShape::Page { page, heading }),
                ..
            } => Some((*page, heading)),
            _ => None,
        }
    }

    pub(crate) fn moved(&self, file: FileAt, item: Option<Cell>) -> Option<Tie> {
        let holder = match &self.holder {
            TieHolder::Nothing { .. } => TieHolder::Nothing { file, item: item? },
            TieHolder::Node {
                key,
                link: Link(LinkShape::Code { role, .. }),
            } => TieHolder::Node {
                key: *key,
                link: Link(LinkShape::Code {
                    role: *role,
                    at: CodeAt { file, item },
                }),
            },
            TieHolder::Node { .. } => return None,
        };
        Some(Tie {
            holder,
            recorder: self.recorder,
            reason: self.reason.clone(),
        })
    }

    pub(crate) fn with_page_heading(&self, heading: Cell) -> Option<Tie> {
        let (key, page) = match &self.holder {
            TieHolder::Node {
                key,
                link: Link(LinkShape::Page { page, .. }),
            } => (*key, *page),
            _ => return None,
        };
        Some(Tie::of_node(
            key,
            LinkShape::Page { page, heading },
            self.recorder,
            self.reason.clone(),
        ))
    }

    pub(crate) fn is_stamped(&self) -> bool {
        self.node().is_some()
            && self
                .role()
                .code_role()
                .is_some_and(|role| role == CodeRole::CARRIES || role == CodeRole::TESTS)
    }
}

impl Word for Tie {
    fn word(&self) -> impl fmt::Display + '_ {
        row_line_text(self, None)
    }
}

impl fmt::Display for Tie {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.holder {
            TieHolder::Node { key, link } => write!(f, "{} {link}", key.word()),
            TieHolder::Nothing { file, item } => {
                write!(f, "none {} {}", file.word(), item.as_str())
            }
        }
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
        TieKey::Node { node, shape: None }
    }

    pub(crate) fn node(&self) -> Option<NodeKey> {
        match self {
            TieKey::Nothing { .. } => None,
            TieKey::Node { node, .. } => Some(*node),
        }
    }

    pub(crate) fn node_role(&self) -> Option<(NodeKey, TieRole)> {
        match self {
            TieKey::Node {
                node,
                shape: Some(shape),
            } => Some((*node, shape.role())),
            TieKey::Nothing { .. } | TieKey::Node { shape: None, .. } => None,
        }
    }
}

fn write_nothing_key(f: &mut fmt::Formatter<'_>, file: &FileAt, item: &Cell) -> fmt::Result {
    write!(
        f,
        ".\t{}\t{}\t{}",
        file.word(),
        item.as_str(),
        TieRole::NONE.word()
    )
}

fn write_shape_key(
    f: &mut fmt::Formatter<'_>,
    node: NodeKey,
    shape: Option<&LinkShape>,
) -> fmt::Result {
    write!(f, "{}\t", node.word())?;
    let Some(shape) = shape else {
        return write!(f, "\t\t{}", TieRole::code(CodeRole::CARRIES).word());
    };
    match shape {
        LinkShape::NoCode { deliverable: None } => f.write_str("\t")?,
        LinkShape::NoCode {
            deliverable: Some(deliverable),
        } => write!(f, "{}\t", deliverable.word())?,
        LinkShape::Code { at, .. } | LinkShape::Verifies { at } => {
            let item = at.item.as_ref().map_or("", Cell::as_str);
            write!(f, "{}\t{item}", at.file.word())?;
        }
        LinkShape::Page { page, heading } => {
            write!(f, "{}:{}\t", page.word(), heading.as_str())?;
        }
    }
    write!(f, "\t{}", shape.role().word())
}

impl Word for TieKey {
    fn word(&self) -> impl fmt::Display + '_ {
        fmt::from_fn(|f| match self {
            TieKey::Nothing { file, item } => write_nothing_key(f, file, item),
            TieKey::Node { node, shape } => write_shape_key(f, *node, shape.as_ref()),
        })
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
        // Compare by content only so line-number shifts do not count as row changes.
        self.tie == other.tie && self.stamp == other.stamp
    }
}

impl Eq for Row {}

impl Row {
    pub(crate) fn unlined(&self) -> Row {
        Row {
            line: None,
            ..self.clone()
        }
    }
}

impl Word for Row {
    fn word(&self) -> impl fmt::Display + '_ {
        row_line_text(&self.tie, self.stamp)
    }
}

fn write_tie_key(f: &mut fmt::Formatter<'_>, tie: &Tie) -> fmt::Result {
    match &tie.holder {
        TieHolder::Nothing { file, item } => write_nothing_key(f, file, item),
        TieHolder::Node { key, link } => write_shape_key(f, *key, Some(&link.0)),
    }
}

fn row_line_text(tie: &Tie, stamp: Option<Stamp>) -> impl fmt::Display + '_ {
    fmt::from_fn(move |f| {
        write_tie_key(f, tie)?;
        write!(f, "\t{}", tie.recorder.word())?;
        let reason = tie.reason.as_ref().map(Cell::as_str);
        match (stamp, reason) {
            (None, None) => Ok(()),
            (None, Some(reason)) => write!(f, "\t\t{reason}"),
            (Some(stamp), None) => write!(f, "\t{}", stamp.word()),
            (Some(stamp), Some(reason)) => write!(f, "\t{}\t{reason}", stamp.word()),
        }
    })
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
        self.text == other.text && self.why == other.why && self.after == other.after
    }
}

impl Eq for UnreadRow {}

fn line_no(index: usize) -> NonZeroU32 {
    u32::try_from(index + 1)
        .ok()
        .and_then(NonZeroU32::new)
        .unwrap_or(NonZeroU32::MAX)
}

fn optional_cell(text: &str) -> Result<Option<Cell>, RowFault> {
    if text.is_empty() {
        return Ok(None);
    }
    text.parse().map(Some).map_err(|_| RowFault::Cells)
}

fn row_target(role: TieRole, text: &str) -> Result<Option<(NodeKey, Option<Place>)>, RowFault> {
    if text.is_empty() {
        return Ok(None);
    }
    if role.is_page() {
        let (page, heading) = text.split_once(':').ok_or(RowFault::Target)?;
        let page = page.parse().map_err(|_| RowFault::Target)?;
        let heading = heading.parse().map_err(|_| RowFault::Target)?;
        return Ok(Some((page, Some(Place::Heading(heading)))));
    }
    if text.contains(':') {
        let file: FileAt = text.parse().map_err(|_| RowFault::Target)?;
        return Ok(Some((file.deliverable, Some(Place::File(file.path)))));
    }
    let deliverable = text.parse().map_err(|_| RowFault::Target)?;
    Ok(Some((deliverable, None)))
}

fn parse_row(text: &str, line: NonZeroU32) -> Result<Row, RowFault> {
    let cells: Vec<&str> = text.split('\t').map(str::trim).collect();
    let &[node, target, item, role, ref rest @ ..] = cells.as_slice() else {
        return Err(RowFault::Cells);
    };
    if rest.len() > 3 {
        return Err(RowFault::Cells);
    }
    let node = match node {
        "." => None,
        key => Some(key.parse().map_err(|_| RowFault::Node)?),
    };
    let role: TieRole = role.parse().map_err(|_| RowFault::Role)?;
    let target = row_target(role, target)?;
    let item = optional_cell(item)?;
    // A missing or empty recorder defaults to worker.
    let recorder = match rest.first().copied() {
        None | Some("") => Recorder::Worker,
        Some(raw) => raw.parse().map_err(|_| RowFault::Recorder)?,
    };
    let stamp = match rest.get(1).copied() {
        None | Some("") => None,
        Some(stamp) => Some(stamp.parse::<Stamp>().map_err(|_| RowFault::Stamp)?),
    };
    let reason = optional_cell(rest.get(2).copied().unwrap_or(""))?;
    let tie = Tie::of(node, role, target, item, recorder, reason).map_err(RowFault::Link)?;
    // Drop stamps on roles that are not stamped (`places`, `verifies`, `page`, and `none`).
    let stamp = stamp.filter(|_| tie.is_stamped());
    Ok(Row {
        tie,
        stamp,
        line: Some(line),
    })
}

pub(crate) fn parse_ties(raw: &str) -> Result<TiesTable, Unresolved> {
    // Scan for conflict markers before header checks so marked files never report a bad header.
    let marked: Vec<NonZeroU32> = (raw.lines().enumerate())
        .filter(|(_, line)| ConflictMarker::of(line.as_bytes()).is_some())
        .map(|(index, _)| line_no(index))
        .collect();
    if !marked.is_empty() {
        return Err(Unresolved::new(Unread::Marked { lines: marked }));
    }
    let mut lines = (raw.lines().enumerate()).filter(|(_, line)| !line.trim().is_empty());
    let Some((_, first)) = lines.next() else {
        return Ok(TiesTable::default());
    };
    if first != TIES_HEADER && first != PRIOR_HEADER {
        let found = (first.strip_prefix(HEADER_PREFIX)).map(|rest| rest.trim().to_owned());
        return Err(Unresolved::new(Unread::Version { found }));
    }
    let mut entries: BTreeMap<TieKey, Row> = BTreeMap::new();
    let mut unread = Vec::new();
    let mut last: Option<TieKey> = None;
    for (index, text) in lines {
        let line = line_no(index);
        let unread_row = |why, after| UnreadRow {
            line,
            text: text.to_owned(),
            why,
            after,
        };
        match parse_row(text, line) {
            Ok(row) => match entries.entry(row.tie.key()) {
                btree_map::Entry::Occupied(_) => {
                    unread.push(unread_row(RowFault::Repeated, last.clone()));
                }
                btree_map::Entry::Vacant(free) => {
                    last = Some(free.key().clone());
                    free.insert(row);
                }
            },
            Err(why) => unread.push(unread_row(why, last.clone())),
        }
    }
    Ok(TiesTable::of_rows(entries, unread))
}

pub(crate) fn write_with_header(write_body: impl FnOnce(&mut String)) -> String {
    let mut text = String::from(TIES_HEADER);
    text.push('\n');
    let header_len = text.len();
    write_body(&mut text);
    // Omit the version header when the table has no valid or unread rows.
    if text.len() == header_len {
        return String::new();
    }
    text
}

pub(crate) fn write_interleaved<'k, W: FnOnce(&mut String)>(
    out: &mut String,
    unread: &[UnreadRow],
    pieces: impl IntoIterator<Item = (&'k TieKey, W)>,
) {
    let mut bad: Vec<&UnreadRow> = unread.iter().collect();
    // Stable sort preserves file order among unread lines sharing an anchor. `None` sorts before all keys.
    bad.sort_by(|left, right| left.after.cmp(&right.after));
    let mut bad = bad.into_iter().peekable();
    let mut write_up_to = |out: &mut String, key: Option<&TieKey>| {
        while let Some(row) = bad.next_if(|row| row.after.as_ref() <= key) {
            let _ = writeln!(out, "{}", row.text);
        }
    };
    write_up_to(out, None);
    for (key, write) in pieces {
        write(out);
        write_up_to(out, Some(key));
    }
    for row in bad {
        let _ = writeln!(out, "{}", row.text);
    }
}

pub(crate) fn table_text<'r>(
    rows: impl IntoIterator<Item = (&'r TieKey, &'r Row)>,
    unread: &[UnreadRow],
) -> String {
    write_with_header(|out| {
        let pieces = rows.into_iter().map(|(key, row)| {
            (key, move |out: &mut String| {
                let _ = writeln!(out, "{}", row.word());
            })
        });
        write_interleaved(out, unread, pieces);
    })
}
