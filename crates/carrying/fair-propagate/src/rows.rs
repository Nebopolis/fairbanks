use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::str::FromStr;

use fair_base::{
    CitedText, FilesAs as _, FindingKind, Mark, MarkedWords, NodeKey, Plainly, RepoPath, SavedWord,
    ShortHash, Unparsed, Unreadable, Word as _,
};
use fair_lang::FindingCites;
use fair_layer::{Joins, LayerWords, Noted, RowAt, RowKind, Seen, WrittenOver};
use fair_project::{Diff, ProjectError, SharedDir, Snapshot};
use serde::{Deserialize, Serialize};

use crate::PropagateError;
use fair_form::{Fault, Format, Print, Printer, Raw};

/// The engine's own kinds of rows, beside the kinds the targets declare and those the host raises.
pub mod kinds {
    use fair_layer::{Joins, RowHead, RowKind, Seen, WrittenOver};

    /// A row the design check found, which it runs again: `check:`.
    pub(crate) static CHECK: RowKind = RowKind {
        head: fair_base::fixed!(RowHead, "check:"),
        rechecked: true,
        land_opens: false,
        joins: Joins::Never,
        written_over: WrittenOver::Never,
        worker_judges: false,
        reviewer_closes: false,
        seen: Seen::ByPlace,
    };
    /// A row of a dropped cascade, while an output stays stale: `dropped-cascade:`.
    pub static CASCADE_DROPPED: RowKind = RowKind {
        head: fair_base::fixed!(RowHead, "dropped-cascade:"),
        rechecked: true,
        land_opens: false,
        joins: Joins::Never,
        written_over: WrittenOver::Never,
        worker_judges: false,
        reviewer_closes: false,
        seen: Seen::ByPlace,
    };
    /// A row of a dropped carry back or import, which an override closes: `dropped:`.
    pub static DROPPED: RowKind = RowKind {
        head: fair_base::fixed!(RowHead, "dropped:"),
        rechecked: false,
        land_opens: false,
        joins: Joins::Never,
        written_over: WrittenOver::Never,
        worker_judges: false,
        reviewer_closes: false,
        seen: Seen::ByPlace,
    };
    /// A row of a hand edit no layer carries back, which a person closes: `hand-edit`.
    pub static HAND_EDIT: RowKind = RowKind {
        head: fair_base::fixed!(RowHead, "hand-edit"),
        rechecked: false,
        land_opens: false,
        joins: Joins::Never,
        written_over: WrittenOver::Always,
        worker_judges: false,
        reviewer_closes: false,
        seen: Seen::ByPlace,
    };
    /// A hand edit of a file or of tie rows that a limited host leaves to the deliverable its detail names, which stays until a host that works on that deliverable takes the edit: `left-out-edit:`.
    pub static LEFT_OUT_EDIT: RowKind = RowKind {
        head: fair_base::fixed!(RowHead, "left-out-edit:"),
        rechecked: true,
        land_opens: false,
        joins: Joins::Never,
        written_over: WrittenOver::Always,
        worker_judges: false,
        reviewer_closes: false,
        seen: Seen::ByPlace,
    };
    /// A row of the ties table whose code an edit's commits moved with nothing to say for certain where, of a role no layer of its kind states, which a person closes: `lost-row`.
    pub static LOST_ROW: RowKind = RowKind {
        head: fair_base::fixed!(RowHead, "lost-row"),
        rechecked: false,
        land_opens: false,
        joins: Joins::Never,
        written_over: WrittenOver::Always,
        worker_judges: false,
        reviewer_closes: false,
        seen: Seen::ByPlace,
    };
    /// A row of a path two tasks that wait on neither wrote: `overlap`.
    pub static OVERLAP: RowKind = RowKind {
        head: fair_base::fixed!(RowHead, "overlap"),
        rechecked: false,
        land_opens: false,
        joins: Joins::Never,
        written_over: WrittenOver::Always,
        worker_judges: false,
        reviewer_closes: false,
        seen: Seen::ByPlace,
    };
    /// A worker attributed a diagnostic to its named file. Only a passing recheck closes it.
    pub static DIAGNOSTIC: RowKind = RowKind {
        head: fair_base::fixed!(RowHead, "diagnostic:"),
        rechecked: false,
        land_opens: false,
        joins: Joins::Whole,
        written_over: WrittenOver::Never,
        worker_judges: false,
        reviewer_closes: false,
        seen: Seen::AboutNoPlace,
    };
    /// A row a worker reported with the `finding` tool: `reported:`.
    pub static REPORTED: RowKind = RowKind {
        head: fair_base::fixed!(RowHead, "reported:"),
        rechecked: false,
        land_opens: false,
        joins: Joins::Whole,
        written_over: WrittenOver::Never,
        worker_judges: true,
        reviewer_closes: true,
        seen: Seen::AboutNoPlace,
    };
    /// A major row of a must rule a carry back rewrote: `must-rewritten`.
    pub static MUST_REWRITTEN: RowKind = RowKind {
        head: fair_base::fixed!(RowHead, "must-rewritten"),
        rechecked: false,
        land_opens: false,
        joins: Joins::Whole,
        written_over: WrittenOver::Never,
        worker_judges: false,
        reviewer_closes: false,
        seen: Seen::ByPlace,
    };
    /// A notice row when a carry back lands with zero `.fair` design changes: `back-no-design-edit`.
    pub static BACK_NO_DESIGN_EDIT: RowKind = RowKind {
        head: fair_base::fixed!(RowHead, "back-no-design-edit"),
        rechecked: false,
        land_opens: false,
        joins: Joins::Whole,
        written_over: WrittenOver::Never,
        worker_judges: false,
        reviewer_closes: false,
        seen: Seen::ByPlace,
    };
    /// A row of an output that still departs from the design after a follow, which a carry of it closes: `departs`.
    pub static DEPARTS: RowKind = RowKind {
        head: fair_base::fixed!(RowHead, "departs"),
        rechecked: false,
        land_opens: false,
        joins: Joins::Never,
        written_over: WrittenOver::Always,
        worker_judges: false,
        reviewer_closes: false,
        seen: Seen::ByPlace,
    };
    /// A row an import or a land finds, which a person or a worker judges: `import:`.
    pub static IMPORT: RowKind = RowKind {
        head: fair_base::fixed!(RowHead, "import:"),
        rechecked: false,
        land_opens: false,
        joins: Joins::Never,
        written_over: WrittenOver::Never,
        worker_judges: true,
        reviewer_closes: false,
        seen: Seen::ByPlace,
    };
    /// A worker's answer that its code carries a changed node as it stands, which only a person closes, its detail the node's fold the answer was given at: `unchanged:`.
    pub static UNCHANGED: RowKind = RowKind {
        head: fair_base::fixed!(RowHead, "unchanged:"),
        rechecked: false,
        land_opens: false,
        joins: Joins::Never,
        written_over: WrittenOver::Never,
        worker_judges: false,
        reviewer_closes: false,
        seen: Seen::ByPlace,
    };

    /// Every kind of the engine's own, in order.
    pub(crate) static ALL: [&RowKind; 14] = [
        &DIAGNOSTIC,
        &IMPORT,
        &CHECK,
        &CASCADE_DROPPED,
        &DROPPED,
        &HAND_EDIT,
        &LEFT_OUT_EDIT,
        &LOST_ROW,
        &OVERLAP,
        &REPORTED,
        &MUST_REWRITTEN,
        &BACK_NO_DESIGN_EDIT,
        &DEPARTS,
        &UNCHANGED,
    ];
}

/// The kinds of rows in use, which a cause's kind is read against; only [`crate::Layers::row_kinds`] gives them.
#[derive(Clone, Debug)]
pub struct RowKinds(Vec<(&'static RowKind, Box<str>)>);

impl RowKinds {
    /// The kinds `kinds`, whose heads the layers checked.
    pub(crate) fn of(kinds: Vec<&'static RowKind>) -> RowKinds {
        RowKinds(
            kinds
                .into_iter()
                .map(|kind| (kind, kind.head.to_string().into_boxed_str()))
                .collect(),
        )
    }

    /// The kind of `row`, if its cause matches a kind in use.
    #[must_use]
    pub fn kind_of(&self, row: &Row) -> Option<&'static RowKind> {
        (self.0.iter())
            .find(|(_, head)| row.cause.as_str().starts_with(&**head))
            .map(|(kind, _)| *kind)
    }
}

/// What raised a row: its text, a kind's head and its detail, or text in no known form. Its kind is read against the kinds in use where a question needs it. Saved and sent as its text.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, SavedWord, fair_base::Leaf)]
pub(crate) struct RowCause(#[parts(text)] Box<str>);

impl RowCause {
    /// The cause of `kind` with `detail`, each space, tab or line break of the detail a dash.
    #[must_use]
    pub(crate) fn of(kind: &'static RowKind, detail: &impl fair_base::Word) -> RowCause {
        let mut out = kind.head.to_string();
        let detail = fair_base::Word::word(detail).to_string();
        out.extend(
            detail
                .chars()
                .map(|c| if c.is_whitespace() { '-' } else { c }),
        );
        RowCause(out.into())
    }

    /// Its text.
    #[must_use]
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

/// The cause a text spells: one word, not empty, with no space, tab or line break.
impl FromStr for RowCause {
    type Err = Unparsed;

    fn from_str(text: &str) -> Result<RowCause, Unparsed> {
        if text.is_empty() || text.contains(char::is_whitespace) {
            return Err(Unparsed::new("row's cause", text));
        }
        Ok(RowCause(text.into()))
    }
}

/// Its text.
impl fair_base::Word for RowCause {
    fn word(&self) -> impl std::fmt::Display + '_ {
        &*self.0
    }
}

/// What a hand edit that a limited host leaves out waits for, the detail of its row: the deliverable, and for tie rows the hash of what they said before the edit. Its text is the key, with a colon and the hash after it where it has one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LeftTo {
    /// The deliverable whose host takes the edit.
    pub deliverable: NodeKey,
    /// What the node's rows of that deliverable said before the edit; none for a file, whose record says it.
    pub before: Option<ShortHash>,
}

impl fair_base::Word for LeftTo {
    fn word(&self) -> impl std::fmt::Display + '_ {
        std::fmt::from_fn(move |f| {
            write!(f, "{}", self.deliverable.word())?;
            match self.before {
                Some(hash) => write!(f, ":{}", hash.word()),
                None => Ok(()),
            }
        })
    }
}

impl FromStr for LeftTo {
    type Err = Unparsed;

    fn from_str(text: &str) -> Result<LeftTo, Unparsed> {
        let refused = || Unparsed::new("deliverable a left-out edit waits for", text);
        let (key, before) = match text.split_once(':') {
            Some((key, hash)) => (key, Some(hash.parse().map_err(|_| refused())?)),
            None => (text, None),
        };
        Ok(LeftTo {
            deliverable: key.parse().map_err(|_| refused())?,
            before,
        })
    }
}

/// What a reported row's place held when the report was made, which a later tip is read against: the code its node's rows tie ([`fair_ties::TiesAt::code_shown`]), what the design says of a node that no code is tied to ([`fair_project::Compared::seen`]), or its file's blob by the short hash of its id. Saved as `code:`, `design:` or `file:` and the hash, `-` for none.
#[derive(Clone, Debug, PartialEq, Eq, fair_base::Leaf, fair_base::SavedWord)]
pub(crate) enum SpokeOf {
    /// The code tied to its node.
    Code(ShortHash),
    /// What the design says of its node, to which no code is tied; none for a node that is gone.
    Design(Option<ShortHash>),
    /// Its file's blob.
    File(Option<ShortHash>),
}

impl SpokeOf {
    /// What `tree` holds at `at`: the code tied to a node, or the node itself where none is, or a path's blob; none for no one place.
    fn at(at: &RowAt, tree: &Snapshot<'_>) -> Result<Option<SpokeOf>, PropagateError> {
        Ok(match at {
            RowAt::Node(node) => {
                let project = tree.at()?;
                let ties = project.ties_at().map_err(ProjectError::from)?;
                Some(if let Some(code) = ties.code_shown(*node) {
                    SpokeOf::Code(code)
                } else {
                    let compared = project.compared().map_err(ProjectError::from)?;
                    SpokeOf::Design(compared.seen(*node))
                })
            }
            RowAt::Path(path) => {
                let blob = tree.blob(path)?;
                Some(SpokeOf::File(
                    blob.map(|blob| ShortHash::of(blob.word().to_string())),
                ))
            }
            RowAt::Nothing => None,
        })
    }
}

/// What marks none in a record's word.
const NONE: &str = "-";

/// Its kind, a colon, and its hash or `-`.
impl fair_base::Word for SpokeOf {
    fn word(&self) -> impl std::fmt::Display + '_ {
        std::fmt::from_fn(move |f| {
            let (kind, hash) = match self {
                SpokeOf::Code(hash) => ("code", &Some(*hash)),
                SpokeOf::Design(hash) => ("design", hash),
                SpokeOf::File(hash) => ("file", hash),
            };
            match hash {
                Some(hash) => write!(f, "{kind}:{}", hash.word()),
                None => write!(f, "{kind}:{NONE}"),
            }
        })
    }
}

/// The record its word spells.
impl FromStr for SpokeOf {
    type Err = Unparsed;

    fn from_str(text: &str) -> Result<SpokeOf, Unparsed> {
        let refused = || Unparsed::new("row's record", text);
        let (kind, hash) = text.split_once(':').ok_or_else(refused)?;
        let hash: Option<ShortHash> =
            ((hash != NONE).then(|| hash.parse()).transpose()).map_err(|_| refused())?;
        match (kind, hash) {
            ("code", Some(hash)) => Ok(SpokeOf::Code(hash)),
            ("design", hash) => Ok(SpokeOf::Design(hash)),
            ("file", hash) => Ok(SpokeOf::File(hash)),
            _ => Err(refused()),
        }
    }
}

/// One open row, keyed by its place and cause. Only this crate makes one, of a noted row's words, a design check's finding, or the rows file's line, so its text is its writer's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, fair_base::Leaf)]
pub struct Row {
    at: RowAt,
    cause: RowCause,
    kind: FindingKind,
    #[parts(text)]
    text: LayerWords,
    /// By the teller of its text.
    #[parts(text)]
    suggested: LayerWords,
    /// What its place held when it was reported, none for a row with no record.
    #[serde(default)]
    spoke_of: Option<SpokeOf>,
    /// Explicit edit targets. Even an empty set supersedes legacy inference from prose.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    targets: Option<BTreeSet<RepoPath>>,
}

/// A row's id: its place and its cause, which a later row of both replaces or joins. It is saved and sent as the text a brief shows it by, its place and its cause apart by a space, so it keys a map too.
#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    fair_base::Leaf,
    fair_base::Spelled,
    fair_base::TextSchema,
)]
#[spelled(sep = " ", what = "row's id", from_end)]
pub struct RowId {
    /// Its place, which may hold a space.
    pub at: RowAt,
    /// Its cause, one word.
    pub(crate) cause: RowCause,
}

/// Words that fit one cell of the rows file, by their teller: each tab and line break in a text piece a space.
fn cell(words: &LayerWords) -> LayerWords {
    let text = (words.text()).refit(|text| text.replace(['\t', '\n', '\r'], " "), usize::MAX);
    words.retold(text)
}

impl Row {
    /// Its line of the rows file: its place, cause, kind, text and suggested edit in their marked form, its text's teller as a mark, its optional record and any explicit targets, apart by tabs. The rows file's one writer of a row.
    fn line(&self) -> String {
        let mut line = format!(
            "{}\t{}\t{}\t{}\t{}\t{}",
            self.at.word(),
            self.cause.word(),
            self.kind.word(),
            MarkedWords(&self.text).word(),
            MarkedWords(&self.suggested).word(),
            Mark(self.text.by()).word()
        );
        if let Some(spoke_of) = &self.spoke_of {
            let _ = write!(line, "\t{}", spoke_of.word());
        }
        if let Some(targets) = &self.targets {
            line.push_str("\ttargets");
            for path in targets {
                let _ = write!(line, "\t{path}");
            }
        }
        line
    }

    /// Records a worker's explicit file list on concrete edits, including an empty list.
    #[must_use]
    pub fn targeting(mut self, targets: Vec<RepoPath>) -> Self {
        if self.kind.concrete_edit() {
            self.targets = Some(targets.into_iter().collect());
        }
        self
    }

    /// The additional paths a concrete edit routes to, absent on older rows.
    #[must_use]
    pub fn targets(&self) -> Option<&BTreeSet<RepoPath>> {
        self.targets.as_ref()
    }
}

/// What starts a comment line of the rows file, which no row reads from and no place's words start with.
const COMMENT: char = fair_project::NamedPlace::COMMENT;

impl Row {
    /// Where it sits.
    #[must_use]
    pub fn at(&self) -> &RowAt {
        &self.at
    }

    /// What sort of finding it is.
    #[must_use]
    pub fn kind(&self) -> FindingKind {
        self.kind
    }

    /// The node of an `unchanged:` row and the fold of it the worker's answer was given at, which a person's agreement stamps its rows at.
    #[must_use]
    pub fn unchanged(&self) -> Option<(NodeKey, ShortHash)> {
        let head = kinds::UNCHANGED.head.to_string();
        let fold = self.cause.as_str().strip_prefix(head.as_str())?;
        Some((self.at.node()?, fold.parse().ok()?))
    }

    /// What a `left-out-edit:` row waits for, none for a row of another kind.
    #[must_use]
    pub fn left_to(&self) -> Option<LeftTo> {
        let head = kinds::LEFT_OUT_EDIT.head.to_string();
        self.cause
            .as_str()
            .strip_prefix(head.as_str())?
            .parse()
            .ok()
    }

    /// Whether `later`, a `left-out-edit:` row of the same place and deliverable, says nothing more than it: it knows what stood there before the first edit.
    #[must_use]
    pub fn covers(&self, later: &Row) -> bool {
        self.at == later.at
            && matches!(
                (self.left_to(), later.left_to()),
                (Some(held), Some(new)) if held.deliverable == new.deliverable
            )
    }

    /// What is open, by its teller.
    #[must_use]
    pub fn text(&self) -> &LayerWords {
        &self.text
    }

    /// An edit that would close it, empty when none, by the teller of its text.
    #[must_use]
    pub fn suggested(&self) -> &LayerWords {
        &self.suggested
    }

    /// The row of a design check finding: on its node, else on its design file, else on nothing, as a finding in std is; none for a gap, what nothing checks, which is no one's work to close.
    #[must_use]
    pub fn found(finding: &fair_lang::Finding) -> Option<Row> {
        if finding.severity().is_gap() {
            return None;
        }
        let at = match (finding.node(), finding.design_file()) {
            (Some(node), _) => RowAt::Node(node),
            (None, Some(file)) => RowAt::Path(RepoPath::from(file)),
            (None, None) => RowAt::Nothing,
        };
        let told: LayerWords = finding.text().clone().widen();
        Some(Row {
            at,
            cause: RowCause::of(&kinds::CHECK, finding.key()),
            kind: FindingKind::from(fair_base::ReportKind::DISAGREEMENT),
            text: told.retold(CitedText::from(finding)),
            suggested: told.retold(CitedText::new()),
            spoke_of: None,
            targets: None,
        })
    }

    /// It as reported over `tree`: with a record of what `tree` holds at its place, which a later tip that holds otherwise reads it outdated by ([`Rows::outdated`]).
    ///
    /// # Errors
    /// The tree's files or ties do not read.
    pub fn spoken_at(self, tree: &Snapshot<'_>) -> Result<Row, PropagateError> {
        Ok(Row {
            spoke_of: SpokeOf::at(&self.at, tree)?,
            ..self
        })
    }

    /// It as the land that opens it leaves its place: a row with a record takes what `tree`, the landed tree, holds there; one with none keeps none.
    ///
    /// # Errors
    /// The tree's files or ties do not read.
    pub fn landed_at(self, tree: &Snapshot<'_>) -> Result<Row, PropagateError> {
        if self.spoke_of.is_none() {
            return Ok(self);
        }
        self.spoken_at(tree)
    }

    /// Its id.
    #[must_use]
    pub fn id(&self) -> RowId {
        RowId {
            at: self.at.clone(),
            cause: self.cause.clone(),
        }
    }
}

/// The row a layer or the engine noted, its text and suggested edit each on one line.
#[must_use]
pub fn row_of_noted(noted: &Noted) -> Row {
    Row {
        at: noted.at().clone(),
        cause: RowCause::of(noted.kind(), noted.detail()),
        kind: noted.finding(),
        text: cell(noted.text()),
        suggested: cell(noted.suggested()),
        spoke_of: None,
        targets: None,
    }
}

/// How many rows are open, by kind, with each major row's id.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, fair_base::Leaf)]
pub struct RowCounts {
    /// The open rows.
    pub total: usize,
    /// The open rows of each finding kind.
    pub kinds: BTreeMap<FindingKind, usize>,
    /// The id of each major row.
    pub major: Vec<RowId>,
}

/// A page of the open rows, with the outdated ones listed apart.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, fair_base::Leaf)]
pub struct RowsPage {
    /// The open rows the pages list, the outdated ones apart.
    pub total: usize,
    /// The place of the page's first row.
    pub from: usize,
    /// The page's rows.
    pub rows: Vec<Row>,
    /// Where the next page starts, none on the last.
    pub next: Option<usize>,
    /// Each open row whose place changed since it was reported ([`Rows::outdated`]), which one decision closes together.
    #[serde(default)]
    pub outdated: Vec<Row>,
}

/// The open rows of one tree, by id, saved and sent as its rows.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, fair_base::Leaf)]
#[serde(from = "Vec<Row>", into = "Vec<Row>")]
pub struct Rows(BTreeMap<RowId, Row>);

/// What the rows file reads as: its rows, and each line in no known form, which a writer leaves as it is.
#[derive(Clone, Debug, Default)]
pub struct RowsRead {
    /// The rows.
    pub rows: Rows,
    /// Each line that does not read.
    pub bad: Vec<UnreadRow>,
    /// Whether line 1 failed the exact version header check.
    pub(crate) version_bad: bool,
}

/// A line of the rows file in no known form, as it was written, by its number from 1.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnreadRow {
    line: usize,
    text: String,
}

/// The line with the file and line number before it.
impl std::fmt::Display for UnreadRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}: {}", Rows::path(), self.line, self.text)
    }
}

fair_base::typed_text!(UnreadRow);

/// The rows of a list, a later row of an id in place of an earlier.
impl From<Vec<Row>> for Rows {
    fn from(rows: Vec<Row>) -> Rows {
        Rows(
            rows.into_iter()
                .map(|mut row| {
                    row.text = cell(&row.text);
                    row.suggested = cell(&row.suggested);
                    (row.id(), row)
                })
                .collect(),
        )
    }
}

/// The rows, in id order.
impl From<Rows> for Vec<Row> {
    fn from(rows: Rows) -> Vec<Row> {
        rows.0.into_values().collect()
    }
}

/// The exact-match first-line version header of the file of open rows.
const HEADER: &str = "# fair-findings 1";
/// The rows file under the shared folder.
const FILE: &str = "findings";
/// How long a joined text grows before it is cut.
const JOINED_CAP: usize = 2048;
/// What marks a joined text that was cut.
const JOINED_CUT: &str = " [cut at 2 KB]";

/// The rows file read: its rows and each line that does not read.
impl Format for RowsRead {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<RowsRead, Fault> {
        Ok(Rows::read(raw.text()?))
    }
}

/// The rows are stored as their text.
impl Print for Rows {
    fn print(&self, out: &mut Printer<'_>) -> std::io::Result<()> {
        out.text(&self.render());
        Ok(())
    }
}

impl Rows {
    /// The file of open rows, under the folder `fair-project` names for the shared files.
    #[must_use]
    pub fn path() -> RepoPath {
        SharedDir::at_top()
            .dir()
            .join(&fair_base::fixed!(RepoPath, FILE))
    }

    /// The rows a snapshot holds, and each line that does not read.
    ///
    /// # Errors
    /// The file does not read as text.
    pub fn at(snapshot: &Snapshot<'_>) -> Result<RowsRead, PropagateError> {
        let read = (snapshot.read_as::<RowsRead>(&Rows::path()))
            .map_err(ProjectError::from)?
            .present()
            .map_err(|fault| {
                let why = Unreadable::undecodable(&Rows::path(), fair_base::said!(&fault));
                ProjectError::from(why)
            })?
            .unwrap_or_default();
        if read.version_bad {
            return Err(PropagateError(crate::PropagateFailed::FindingsVersion));
        }
        Ok(read)
    }

    /// The rows `text` holds, the rows file's one read.
    fn read(text: &str) -> RowsRead {
        let mut read = RowsRead::default();
        let mut non_empty = text
            .lines()
            .enumerate()
            .filter(|(_, line)| !line.trim().is_empty());
        let Some((first_at, first)) = non_empty.next() else {
            return read;
        };
        let is_conflict = first.starts_with("<<<<<<<")
            || first.starts_with("=======")
            || first.starts_with(">>>>>>>");
        if is_conflict {
            read.bad.push(UnreadRow {
                line: first_at + 1,
                text: first.to_owned(),
            });
            return read;
        }
        if first != HEADER {
            read.version_bad = true;
            return read;
        }
        for (at, line) in non_empty {
            if line.starts_with(COMMENT) {
                continue;
            }
            let row = match line.split('\t').collect::<Vec<_>>().as_slice() {
                [place, cause, kind, text, suggested, by, tail @ ..] => (|| {
                    let (spoke_of, targets) = match tail {
                        ["targets", paths @ ..] => (None, Some(paths)),
                        [record, "targets", paths @ ..] => {
                            (Some(record.parse().ok()?), Some(paths))
                        }
                        [record] => (Some(record.parse().ok()?), None),
                        [] => (None, None),
                        _ => return None,
                    };
                    let targets = targets
                        .map(|paths| {
                            paths
                                .iter()
                                .map(|path| path.parse())
                                .collect::<Result<BTreeSet<RepoPath>, _>>()
                        })
                        .transpose()
                        .ok()?;
                    let kind: FindingKind = kind.parse().ok()?;
                    if targets.is_some() && !kind.concrete_edit() {
                        return None;
                    }
                    let by: fair_layer::Teller = Mark::read(by).ok()?;
                    Some(Row {
                        at: place.parse().ok()?,
                        cause: cause.parse().ok()?,
                        kind,
                        text: LayerWords::read_marked(by.clone(), text).ok()?,
                        suggested: LayerWords::read_marked(by, suggested).ok()?,
                        spoke_of,
                        targets,
                    })
                })(),
                _ => None,
            };
            match row {
                Some(row) => {
                    read.rows.0.insert(row.id(), row);
                }
                None => read.bad.push(UnreadRow {
                    line: at + 1,
                    text: line.to_owned(),
                }),
            }
        }
        read
    }

    /// The rows as a write of the tree takes them: none when no row is open, so no empty file stays.
    #[must_use]
    pub fn file(&self) -> Option<&Rows> {
        (!self.0.is_empty()).then_some(self)
    }

    /// The file's text.
    fn render(&self) -> String {
        if self.0.is_empty() {
            return String::new();
        }
        let mut out = String::from(HEADER);
        out.push('\n');
        for row in self.0.values() {
            let _ = writeln!(out, "{}", row.line());
        }
        out
    }

    /// The rows a reviewer of a range reads, in id order: those of `paths` and `nodes`, and those whose kind in `kinds` a range always shows.
    #[must_use]
    pub fn for_range(
        &self,
        paths: &Diff,
        nodes: &BTreeSet<fair_base::NodeKey>,
        kinds: &RowKinds,
    ) -> Vec<&Row> {
        let on_range = |row: &Row| {
            let seen = kinds.kind_of(row).map_or(Seen::ByPlace, |kind| kind.seen);
            seen.shown_for(
                &row.at,
                |key| nodes.contains(&key),
                |path| paths.contains_key(path),
            )
        };
        self.0.values().filter(|row| on_range(row)).collect()
    }

    /// The rows that hold a tip unsettled, in id order: each whose kind is major (`fair_base::FindingKind::major`), which only a person closes, and that stands on one of `changed`: a row at a node on that node, a row at a file on the nodes `ties` ties there (`fair_ties::TiesAt::nodes_at`), as `Seen::shown_for` reads a place.
    #[must_use]
    pub fn standing(
        &self,
        changed: &BTreeSet<fair_base::NodeKey>,
        ties: &fair_ties::TiesAt,
    ) -> Vec<&Row> {
        let stands = |row: &Row| {
            row.kind.major()
                && Seen::ByPlace.shown_for(
                    &row.at,
                    |key| changed.contains(&key),
                    |path| ties.nodes_at(path).iter().any(|key| changed.contains(key)),
                )
        };
        self.0.values().filter(|row| stands(row)).collect()
    }

    /// Each row, in id order, read in place.
    pub fn iter(&self) -> impl Iterator<Item = &Row> {
        self.0.values()
    }

    /// The nodes of the open `unchanged:` rows: those whose code waits on a person's agreement that it carries them as it stands.
    #[must_use]
    pub fn unchanged(&self) -> BTreeSet<NodeKey> {
        (self.iter())
            .filter_map(|row| Some(row.unchanged()?.0))
            .collect()
    }

    /// The row `id`.
    #[must_use]
    pub fn get(&self, id: &RowId) -> Option<&Row> {
        self.0.get(id)
    }

    /// Whether an open row of `kind` with no detail sits at `at`.
    #[must_use]
    pub fn has_kind_at(&self, at: &RowAt, kind: &'static RowKind) -> bool {
        let id = RowId {
            at: at.clone(),
            cause: RowCause::of(kind, &fair_base::SavedText::new()),
        };
        self.0.contains_key(&id)
    }

    /// How many rows are open, by kind, with each major row's id.
    #[must_use]
    pub fn counts(&self) -> RowCounts {
        let mut kinds: BTreeMap<FindingKind, usize> = BTreeMap::new();
        let mut major = Vec::new();
        for row in self.0.values() {
            *kinds.entry(row.kind).or_insert(0) += 1;
            if row.kind.major() {
                major.push(row.id());
            }
        }
        RowCounts {
            total: self.0.len(),
            kinds,
            major,
        }
    }

    /// One page of the open rows from `from`, at most `limit` rows, each of `outdated` listed apart.
    #[must_use]
    pub fn page(&self, from: usize, limit: usize, outdated: &BTreeSet<RowId>) -> RowsPage {
        let (apart, listed): (Vec<&Row>, Vec<&Row>) =
            (self.0.values()).partition(|row| outdated.contains(&row.id()));
        let total = listed.len();
        let rows: Vec<Row> = (listed.into_iter().skip(from).take(limit).cloned()).collect();
        let next = (from + rows.len() < total).then_some(from + rows.len());
        RowsPage {
            total,
            from,
            rows,
            next,
            outdated: apart.into_iter().cloned().collect(),
        }
    }

    /// The rows, in id order, whose record says their place held otherwise when they were reported than `tree` holds it now: a node whose tied code changed or was first tied, a node with no code whose text in the design changed, or a file that changed or is gone. A row with no record is never outdated.
    ///
    /// # Errors
    /// The tree's files or ties do not read.
    pub fn outdated(&self, tree: &Snapshot<'_>) -> Result<Vec<&Row>, PropagateError> {
        let mut outdated = Vec::new();
        for row in self.0.values() {
            let Some(spoke_of) = &row.spoke_of else {
                continue;
            };
            if SpokeOf::at(&row.at, tree)?.as_ref() != Some(spoke_of) {
                outdated.push(row);
            }
        }
        Ok(outdated)
    }

    /// Adds `row`, joining an open row of its id as its kind in `kinds` joins; not one that an open row covers.
    pub fn add(&mut self, mut row: Row, kinds: &RowKinds) {
        if row.left_to().is_some() && self.0.values().any(|open| open.covers(&row)) {
            return;
        }
        row.text = cell(&row.text);
        row.suggested = cell(&row.suggested);
        let id = row.id();
        let joins = kinds.kind_of(&row).map_or(Joins::Never, |kind| kind.joins);
        if let Some(was) = self.0.get(&id) {
            if joins != Joins::Never
                && let Some(targets) = &was.targets
            {
                row.targets
                    .get_or_insert_with(BTreeSet::new)
                    .extend(targets.iter().cloned());
            }
            match joins {
                Joins::Never => {}
                Joins::Whole => {
                    row.text = joined(&was.text, &row.text);
                    row.suggested = joined(&was.suggested, &row.suggested);
                }
                Joins::Suggestion => row.suggested = joined(&was.suggested, &row.suggested),
            }
        }
        self.0.insert(id, row);
    }

    /// Close only the diagnostic rows for a whole check proved passing on the settling tip.
    pub fn passed_check(&mut self, check: &impl fair_base::Word) -> Vec<Row> {
        let cause = RowCause::of(&kinds::DIAGNOSTIC, check);
        let mut closed = Vec::new();
        self.0.retain(|_, row| {
            if row.cause == cause {
                closed.push(row.clone());
                false
            } else {
                true
            }
        });
        closed
    }

    /// Whether a worker's judgement can close the row `id`, by its kind in `kinds`.
    #[must_use]
    pub fn worker_judges(&self, id: &RowId, kinds: &RowKinds) -> bool {
        self.closable(id, kinds, |kind| kind.worker_judges)
    }

    /// Whether a reviewer can close the row `id`, by its kind in `kinds`.
    #[must_use]
    pub fn reviewer_closes(&self, id: &RowId, kinds: &RowKinds) -> bool {
        self.closable(id, kinds, |kind| kind.reviewer_closes)
    }

    /// Whether the open row `id` is no major one and its kind's `closes` holds.
    fn closable(&self, id: &RowId, kinds: &RowKinds, closes: impl Fn(&RowKind) -> bool) -> bool {
        self.0
            .get(id)
            .is_some_and(|row| !row.kind.major() && kinds.kind_of(row).is_some_and(closes))
    }

    /// The rows `now`, a recheck, no longer finds of the kinds in `kinds` that recheck, which it closes; a row it still finds takes its new text.
    pub fn recheck(&mut self, now: &Rows, kinds: &RowKinds) -> Vec<Row> {
        let mut closed = Vec::new();
        self.0.retain(|id, row| {
            if !kinds.kind_of(row).is_some_and(|kind| kind.rechecked) {
                return true;
            }
            if let Some(held) = now.0.get(id) {
                row.text.clone_from(&held.text);
                true
            } else {
                closed.push(row.clone());
                false
            }
        });
        closed
    }

    /// The rows a land that wrote `written` closes by their kinds in `kinds`, and the run of `applied` that applies a row's edit.
    pub fn written_over(
        &mut self,
        written: &BTreeSet<RepoPath>,
        applied: Option<&RowId>,
        kinds: &RowKinds,
    ) -> Vec<Row> {
        let mut closed = Vec::new();
        self.0.retain(|id, row| {
            let answered = match kinds
                .kind_of(row)
                .map_or(WrittenOver::Never, |k| k.written_over)
            {
                WrittenOver::Always => true,
                WrittenOver::Applied => applied == Some(id),
                WrittenOver::Never => false,
            };
            let over = answered && row.at.path().is_some_and(|path| written.contains(path));
            if over {
                closed.push(row.clone());
            }
            !over
        });
        closed
    }

    /// Takes the rows `ids` names off the open ones, and gives them.
    pub fn take<'i>(&mut self, ids: impl IntoIterator<Item = &'i RowId>) -> Vec<Row> {
        (ids.into_iter())
            .filter_map(|id| self.0.remove(id))
            .collect()
    }

    /// Closes the rows `closes` names, each with why, as its closer sent it, and gives them.
    pub fn close(&mut self, closes: &BTreeMap<RowId, fair_base::SentWords>) -> Vec<Row> {
        let mut gone = Vec::new();
        for (id, why) in closes {
            if let Some(row) = self.0.remove(id) {
                gone.push(Row {
                    text: cell(&LayerWords::from(why.clone())),
                    ..row
                });
            }
        }
        gone
    }

    /// The rows open now that `before` lacked, or whose text or targets changed.
    #[must_use]
    pub fn opened_since(&self, before: &Rows) -> Vec<Row> {
        (self.0.iter())
            .filter(|(id, row)| {
                before
                    .0
                    .get(*id)
                    .is_none_or(|was| was.text != row.text || was.targets != row.targets)
            })
            .map(|(_, row)| row.clone())
            .collect()
    }

    /// The rows after an undo of the land that moved `onto` to `landed`: what it opened goes, and what it closed comes back.
    pub fn undo_land(&mut self, landed: &Rows, onto: &Rows) {
        for id in landed.0.keys() {
            if !onto.0.contains_key(id) {
                self.0.remove(id);
            }
        }
        for (id, row) in &onto.0 {
            if !landed.0.contains_key(id) {
                self.0.entry(id.clone()).or_insert_with(|| row.clone());
            }
        }
    }
}

/// `was` and `new` joined, cut at the cap, when one teller told both: `new` where it holds the whole of `was`, else `was` and each sentence of `new` that is none of `was`'s; where their tellers differ, `new` alone, so no words stand under a teller that did not tell them.
fn joined(was: &LayerWords, new: &LayerWords) -> LayerWords {
    if was.by() != new.by() {
        return new.clone();
    }
    let (was_shown, new_shown) = (Plainly(was).to_string(), Plainly(new).to_string());
    if new_shown.contains(&was_shown) {
        return new.clone();
    }
    let held: BTreeSet<String> = (sentences(was.text()).iter())
        .map(|sentence| Plainly(sentence).to_string())
        .collect();
    let mut both = was.text().clone();
    let mut added = false;
    for sentence in sentences(new.text()) {
        if !held.contains(&Plainly(&sentence).to_string()) {
            both = both.text(" ").then(&sentence);
            added = true;
        }
    }
    if !added {
        return was.clone();
    }
    let text = if Plainly(&both).to_string().len() <= JOINED_CAP {
        both
    } else {
        (both.refit(str::to_owned, JOINED_CAP - JOINED_CUT.len())).text(JOINED_CUT)
    };
    was.retold(text)
}

/// The sentences of `text`, each ending at a `.`, `!` or `?` that white space follows, with the white space between them dropped.
fn sentences(text: &CitedText<FindingCites>) -> Vec<CitedText<FindingCites>> {
    struct Split {
        done: Vec<CitedText<FindingCites>>,
        now: CitedText<FindingCites>,
    }
    impl fair_base::Render<FindingCites> for Split {
        fn text(&mut self, text: &str) -> std::fmt::Result {
            let mut rest = if self.now.is_empty() {
                text.trim_start()
            } else {
                text
            };
            let end = |rest: &str| {
                (rest.char_indices())
                    .find(|(at, c)| {
                        matches!(c, '.' | '!' | '?')
                            && rest[at + 1..].starts_with(char::is_whitespace)
                    })
                    .map(|(at, _)| at + 1)
            };
            while let Some(at) = end(rest) {
                self.done
                    .push(std::mem::take(&mut self.now).text(&rest[..at]));
                rest = rest[at..].trim_start();
            }
            self.now = std::mem::take(&mut self.now).text(rest);
            Ok(())
        }

        fn reference(&mut self, to: &FindingCites) -> std::fmt::Result {
            self.now = std::mem::take(&mut self.now).cite(to.clone());
            Ok(())
        }
    }
    let mut split = Split {
        done: Vec::new(),
        now: CitedText::new(),
    };
    let rendered = fair_base::TypedText::render(text, &mut split);
    debug_assert!(rendered.is_ok(), "splitting pieces refuses none");
    if !split.now.is_empty() {
        split.done.push(split.now);
    }
    split.done
}

#[cfg(test)]
mod tests {
    use fair_base::{Plainly, RepoPath, ReportKind};
    use fair_layer::{Joins, RowHead, RowKind, Seen, WrittenOver};

    use super::*;

    static DOC_BEHIND: RowKind = RowKind {
        head: fair_base::fixed!(RowHead, "doc-behind"),
        rechecked: false,
        land_opens: false,
        joins: Joins::Suggestion,
        written_over: WrittenOver::Applied,
        worker_judges: false,
        reviewer_closes: false,
        seen: Seen::ByPlace,
    };

    fn behind_row(change: &str, suggestion: &str) -> super::Row {
        let path: RepoPath = "guide.md".parse().expect("path");
        let noted = Noted::new(
            &DOC_BEHIND,
            RowAt::Path(path),
            FindingKind::from(ReportKind::CONCRETE_EDIT_NEEDED),
            fair_base::said!(change),
        )
        .suggesting(CitedText::from(suggestion));
        row_of_noted(&noted)
    }

    #[test]
    fn diagnostic_closure_requires_the_matching_check_even_after_an_edit() {
        let kinds = RowKinds::of(vec![&super::kinds::DIAGNOSTIC]);
        let name = fair_base::fixed!(RepoPath, "compile");
        let row = row_of_noted(
            &Noted::new(
                &super::kinds::DIAGNOSTIC,
                RowAt::Path(fair_base::fixed!(RepoPath, "src/lib.rs")),
                FindingKind::from(ReportKind::CONCRETE_EDIT_NEEDED),
                fair_base::said!("Fix return type"),
            )
            .detailed(&name),
        )
        .targeting(Vec::new());
        let mut rows = Rows::read(&Rows::from(vec![row.clone()]).render()).rows;
        rows.add(row.clone(), &kinds);
        assert!(!rows.worker_judges(&row.id(), &kinds));
        assert!(!rows.reviewer_closes(&row.id(), &kinds));
        assert_eq!(
            rows.written_over(
                &[fair_base::fixed!(RepoPath, "src/lib.rs")].into(),
                None,
                &kinds
            ),
            vec![]
        );
        assert_eq!(
            rows.passed_check(&fair_base::fixed!(RepoPath, "other")),
            vec![]
        );
        assert_eq!(rows.passed_check(&name), vec![row]);
        assert_eq!(rows.passed_check(&name), vec![]);
    }

    #[test]
    fn concrete_edit_targets_survive_joins_and_round_trip_separately_from_prose() {
        let kinds = RowKinds::of(vec![&DOC_BEHIND]);
        let legacy = behind_row("see src/unrelated.rs", "repair");
        let mut rows = Rows::from(vec![legacy.clone()]);
        let reread = Rows::read(&rows.render());
        assert_eq!(reread.rows.iter().next(), Some(&legacy));
        rows.add(legacy.clone().targeting(Vec::new()), &kinds);
        let empty = Rows::read(&rows.render()).rows;
        assert!(empty.iter().next().unwrap().targets().unwrap().is_empty());
        for path in ["src/b.rs", "src/a.rs", "src/a.rs"] {
            rows.add(
                legacy.clone().targeting(vec![path.parse().unwrap()]),
                &kinds,
            );
        }
        assert_eq!(rows.opened_since(&empty).len(), 1);
        let rendered = rows.render();
        assert!(
            rendered.contains("\ttargets\tsrc/a.rs\tsrc/b.rs\n"),
            "{rendered}"
        );
        assert_eq!(Rows::read(&rendered).rows.render(), rendered);
        assert_eq!(
            Rows::read(&rendered.replace("src/b.rs", "../b.rs"))
                .bad
                .len(),
            1
        );
    }

    #[test]
    fn doc_behind_joins_each_section_once_and_caps_at_2_kb_after_second_cascade() {
        let kinds = RowKinds::of(vec![&DOC_BEHIND]);
        let mut rows = Rows::default();

        // First cascade leaves section `limits` behind.
        let s1 = "Under the heading `limits`, say what the design now says: max_items = 100";
        rows.add(behind_row("c1", s1), &kinds);
        // Second cascade repeats `limits`: kept once.
        rows.add(behind_row("c2", s1), &kinds);
        let row = rows.iter().next().expect("row");
        let shown = Plainly(&row.suggested).to_string();
        assert_eq!(shown.matches("`limits`").count(), 1, "{shown}");

        // Next cascade adds section `next_item`: both appear once.
        let s2 = "Under the heading `next_item`, say what the design now says: n + 2";
        rows.add(behind_row("c3", s2), &kinds);
        let row = rows.iter().next().expect("row");
        let shown = Plainly(&row.suggested).to_string();
        assert_eq!(shown.matches("`limits`").count(), 1, "{shown}");
        assert_eq!(shown.matches("`next_item`").count(), 1, "{shown}");
        assert!(shown.len() <= JOINED_CAP, "len={}", shown.len());

        // Large second cascade exceeds 2048 bytes: cut cleanly at or under 2048 bytes.
        let big = format!(
            "Under the heading `huge`, say what the design now says: {}",
            "x".repeat(2500)
        );
        rows.add(behind_row("c4", &big), &kinds);
        let row = rows.iter().next().expect("row");
        let shown = Plainly(&row.suggested).to_string();
        assert!(shown.len() <= JOINED_CAP, "len={}", shown.len());
        assert!(shown.ends_with(JOINED_CUT), "{shown}");
    }

    #[test]
    fn rows_from_normalizes_tabs_and_line_breaks_so_opened_since_is_empty() {
        let noted = Noted::new(
            &kinds::CHECK,
            RowAt::Nothing,
            FindingKind::from(fair_base::ReportKind::DISAGREEMENT),
            fair_base::said!("first line\nsecond\tline"),
        )
        .suggesting(CitedText::from("fix\nhere"));
        let raw = row_of_noted(&noted);
        let mut added = Rows::default();
        added.add(raw.clone(), &RowKinds::of(vec![&kinds::CHECK]));
        let from_vec = Rows::from(vec![raw]);
        assert!(
            from_vec.opened_since(&added).is_empty(),
            "expected no newly opened rows: {:?}",
            from_vec.opened_since(&added)
        );
        let rendered = from_vec.render();
        assert!(rendered.starts_with("# fair-findings 1\n"), "{rendered}");
        let reread = Rows::read(&rendered);
        assert!(!reread.version_bad);
        assert!(reread.bad.is_empty(), "{:?}", reread.bad);
        assert_eq!(from_vec.opened_since(&reread.rows), Vec::<Row>::new());

        let unversioned = Rows::read(rendered.strip_prefix("# fair-findings 1\n").unwrap());
        assert!(unversioned.version_bad);
        let mismatched =
            Rows::read(&rendered.replacen("# fair-findings 1", "# fair-findings 2", 1));
        assert!(mismatched.version_bad);
    }
}
