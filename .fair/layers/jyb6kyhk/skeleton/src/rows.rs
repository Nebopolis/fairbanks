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
    pub(crate) static ALL: [&RowKind; 13] = [
        &DIAGNOSTIC,
        &IMPORT,
        &CHECK,
        &CASCADE_DROPPED,
        &DROPPED,
        &HAND_EDIT,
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
        todo!()
    }

    /// The kind of `row`, if its cause matches a kind in use.
    #[must_use]
    pub fn kind_of(&self, row: &Row) -> Option<&'static RowKind> {
        todo!()
    }
}

/// What raised a row: its text, a kind's head and its detail, or text in no known form. Its kind is read against the kinds in use where a question needs it. Saved and sent as its text.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, SavedWord, fair_base::Leaf)]
pub(crate) struct RowCause(#[parts(text)] Box<str>);

impl RowCause {
    /// The cause of `kind` with `detail`, each space, tab or line break of the detail a dash.
    #[must_use]
    pub(crate) fn of(kind: &'static RowKind, detail: &impl fair_base::Word) -> RowCause {
        todo!()
    }

    /// Its text.
    #[must_use]
    pub(crate) fn as_str(&self) -> &str {
        todo!()
    }
}

/// The cause a text spells: one word, not empty, with no space, tab or line break.
impl FromStr for RowCause {
    type Err = Unparsed;

    fn from_str(text: &str) -> Result<RowCause, Unparsed> {
        todo!()
    }
}

/// Its text.
impl fair_base::Word for RowCause {
    fn word(&self) -> impl std::fmt::Display + '_ {
        todo!()
    }
}

/// What a reported row's place held when the report was made, which a later tip is read against: the code its node's rows tie ([`fair_ties::TiesAt::code_shown`]), or its file's blob by the short hash of its id, each none where there was none. Saved as `code:` or `file:` and the hash, `-` for none.
#[derive(Clone, Debug, PartialEq, Eq, fair_base::Leaf, fair_base::SavedWord)]
pub(crate) enum SpokeOf {
    /// The code tied to its node.
    Code(Option<ShortHash>),
    /// Its file's blob.
    File(Option<ShortHash>),
}

impl SpokeOf {
    /// What `tree` holds at `at`: the code tied to a node, or a path's blob; none for no one place.
    fn at(at: &RowAt, tree: &Snapshot<'_>) -> Result<Option<SpokeOf>, PropagateError> {
        todo!()
    }
}

/// What marks none in a record's word.
const NONE: &str = "-";

/// Its kind, a colon, and its hash or `-`.
impl fair_base::Word for SpokeOf {
    fn word(&self) -> impl std::fmt::Display + '_ {
        todo!()
    }
}

/// The record its word spells.
impl FromStr for SpokeOf {
    type Err = Unparsed;

    fn from_str(text: &str) -> Result<SpokeOf, Unparsed> {
        todo!()
    }
}

/// One open row of `.fair/findings`, keyed by its place and cause. Only this crate makes one, of a noted row's words, a design check's finding, or the rows file's line, so its text is its writer's.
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
    todo!()
}

impl Row {
    /// Its line of the rows file: its place, cause, kind, text and suggested edit in their marked form, its text's teller as a mark, its optional record and any explicit targets, apart by tabs. The rows file's one writer of a row.
    fn line(&self) -> String {
        todo!()
    }

    /// Records a worker's explicit file list on concrete edits, including an empty list.
    #[must_use]
    pub fn targeting(mut self, targets: Vec<RepoPath>) -> Self {
        todo!()
    }

    /// The additional paths a concrete edit routes to, absent on older rows.
    #[must_use]
    pub fn targets(&self) -> Option<&BTreeSet<RepoPath>> {
        todo!()
    }
}

/// What starts a comment line of the rows file, which no row reads from and no place's words start with.
const COMMENT: char = fair_project::NamedPlace::COMMENT;

impl Row {
    /// Where it sits.
    #[must_use]
    pub fn at(&self) -> &RowAt {
        todo!()
    }

    /// What sort of finding it is.
    #[must_use]
    pub fn kind(&self) -> FindingKind {
        todo!()
    }

    /// The node of an `unchanged:` row and the fold of it the worker's answer was given at, which a person's agreement stamps its rows at.
    #[must_use]
    pub fn unchanged(&self) -> Option<(NodeKey, ShortHash)> {
        todo!()
    }

    /// What is open, by its teller.
    #[must_use]
    pub fn text(&self) -> &LayerWords {
        todo!()
    }

    /// An edit that would close it, empty when none, by the teller of its text.
    #[must_use]
    pub fn suggested(&self) -> &LayerWords {
        todo!()
    }

    /// The row of a design check finding: on its node, else on its design file, else on nothing, as a finding in std is; none for a gap, what nothing checks, which is no one's work to close.
    #[must_use]
    pub fn found(finding: &fair_lang::Finding) -> Option<Row> {
        todo!()
    }

    /// It as reported over `tree`: with a record of what `tree` holds at its place, which a later tip that holds otherwise reads it outdated by ([`Rows::outdated`]).
    ///
    /// # Errors
    /// The tree's files or ties do not read.
    pub fn spoken_at(self, tree: &Snapshot<'_>) -> Result<Row, PropagateError> {
        todo!()
    }

    /// It as the land that opens it leaves its place: a row with a record takes what `tree`, the landed tree, holds there; one with none keeps none.
    ///
    /// # Errors
    /// The tree's files or ties do not read.
    pub fn landed_at(self, tree: &Snapshot<'_>) -> Result<Row, PropagateError> {
        todo!()
    }

    /// Its id.
    #[must_use]
    pub fn id(&self) -> RowId {
        todo!()
    }
}

/// The row a layer or the engine noted, its text and suggested edit each on one line.
#[must_use]
pub fn row_of_noted(noted: &Noted) -> Row {
    todo!()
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
        todo!()
    }
}

fair_base::typed_text!(UnreadRow);

/// The rows of a list, a later row of an id in place of an earlier.
impl From<Vec<Row>> for Rows {
    fn from(rows: Vec<Row>) -> Rows {
        todo!()
    }
}

/// The rows, in id order.
impl From<Rows> for Vec<Row> {
    fn from(rows: Rows) -> Vec<Row> {
        todo!()
    }
}

/// The exact-match first-line version header of `.fair/findings`.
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
        todo!()
    }
}

/// The rows are stored as their text.
impl Print for Rows {
    fn print(&self, out: &mut Printer<'_>) -> std::io::Result<()> {
        todo!()
    }
}

impl Rows {
    /// The rows file, `.fair/findings`, under the folder `fair-project` names for the shared files.
    #[must_use]
    pub fn path() -> RepoPath {
        todo!()
    }

    /// The rows a snapshot holds, and each line that does not read.
    ///
    /// # Errors
    /// The file does not read as text.
    pub fn at(snapshot: &Snapshot<'_>) -> Result<RowsRead, PropagateError> {
        todo!()
    }

    /// The rows `text` holds, the rows file's one read.
    fn read(text: &str) -> RowsRead {
        todo!()
    }

    /// The rows as a write of the tree takes them: none when no row is open, so no empty file stays.
    #[must_use]
    pub fn file(&self) -> Option<&Rows> {
        todo!()
    }

    /// The file's text.
    fn render(&self) -> String {
        todo!()
    }

    /// The rows a reviewer of a range reads, in id order: those of `paths` and `nodes`, and those whose kind in `kinds` a range always shows.
    #[must_use]
    pub fn for_range(
        &self,
        paths: &Diff,
        nodes: &BTreeSet<fair_base::NodeKey>,
        kinds: &RowKinds,
    ) -> Vec<&Row> {
        todo!()
    }

    /// The rows that hold a tip unsettled, in id order: each whose kind is major ([`fair_base::FindingKind::major`]), which only a person closes, and that stands on one of `changed`: a row at a node on that node, a row at a file on the nodes `ties` ties there ([`fair_ties::TiesAt::nodes_at`]), as [`Seen::shown_for`] reads a place.
    #[must_use]
    pub fn standing(
        &self,
        changed: &BTreeSet<fair_base::NodeKey>,
        ties: &fair_ties::TiesAt,
    ) -> Vec<&Row> {
        todo!()
    }

    /// Each row, in id order, read in place.
    pub fn iter(&self) -> impl Iterator<Item = &Row> {
        todo!()
    }

    /// The nodes of the open `unchanged:` rows: those whose code waits on a person's agreement that it carries them as it stands.
    #[must_use]
    pub fn unchanged(&self) -> BTreeSet<NodeKey> {
        todo!()
    }

    /// The row `id`.
    #[must_use]
    pub fn get(&self, id: &RowId) -> Option<&Row> {
        todo!()
    }

    /// Whether an open row of `kind` with no detail sits at `at`.
    #[must_use]
    pub fn has_kind_at(&self, at: &RowAt, kind: &'static RowKind) -> bool {
        todo!()
    }

    /// How many rows are open, by kind, with each major row's id.
    #[must_use]
    pub fn counts(&self) -> RowCounts {
        todo!()
    }

    /// One page of the open rows from `from`, at most `limit` rows, each of `outdated` listed apart.
    #[must_use]
    pub fn page(&self, from: usize, limit: usize, outdated: &BTreeSet<RowId>) -> RowsPage {
        todo!()
    }

    /// The rows, in id order, whose record says their place held otherwise when they were reported than `tree` holds it now: a node whose tied code changed or was first tied, or a file that changed or is gone. A row with no record is never outdated.
    ///
    /// # Errors
    /// The tree's files or ties do not read.
    pub fn outdated(&self, tree: &Snapshot<'_>) -> Result<Vec<&Row>, PropagateError> {
        todo!()
    }

    /// Adds `row`, joining an open row of its id as its kind in `kinds` joins.
    pub fn add(&mut self, mut row: Row, kinds: &RowKinds) {
        todo!()
    }

    /// Close only the diagnostic rows for a whole check proved passing on the settling tip.
    pub fn passed_check(&mut self, check: &impl fair_base::Word) -> Vec<Row> {
        todo!()
    }

    /// Whether a worker's judgement can close the row `id`, by its kind in `kinds`.
    #[must_use]
    pub fn worker_judges(&self, id: &RowId, kinds: &RowKinds) -> bool {
        todo!()
    }

    /// Whether a reviewer can close the row `id`, by its kind in `kinds`.
    #[must_use]
    pub fn reviewer_closes(&self, id: &RowId, kinds: &RowKinds) -> bool {
        todo!()
    }

    /// Whether the open row `id` is no major one and its kind's `closes` holds.
    fn closable(&self, id: &RowId, kinds: &RowKinds, closes: impl Fn(&RowKind) -> bool) -> bool {
        todo!()
    }

    /// The rows `now`, a recheck, no longer finds of the kinds in `kinds` that recheck, which it closes; a row it still finds takes its new text.
    pub fn recheck(&mut self, now: &Rows, kinds: &RowKinds) -> Vec<Row> {
        todo!()
    }

    /// The rows a land that wrote `written` closes by their kinds in `kinds`, and the run of `applied` that applies a row's edit.
    pub fn written_over(
        &mut self,
        written: &BTreeSet<RepoPath>,
        applied: Option<&RowId>,
        kinds: &RowKinds,
    ) -> Vec<Row> {
        todo!()
    }

    /// Closes the rows `closes` names, each with why, as its closer sent it, and gives them.
    pub fn close(&mut self, closes: &BTreeMap<RowId, fair_base::SentWords>) -> Vec<Row> {
        todo!()
    }

    /// The rows open now that `before` lacked, or whose text or targets changed.
    #[must_use]
    pub fn opened_since(&self, before: &Rows) -> Vec<Row> {
        todo!()
    }

    /// The rows after an undo of the land that moved `onto` to `landed`: what it opened goes, and what it closed comes back.
    pub fn undo_land(&mut self, landed: &Rows, onto: &Rows) {
        todo!()
    }
}

/// `was` and `new` joined, cut at the cap, when one teller told both: `new` where it holds the whole of `was`, else `was` and each sentence of `new` that is none of `was`'s; where their tellers differ, `new` alone, so no words stand under a teller that did not tell them.
fn joined(was: &LayerWords, new: &LayerWords) -> LayerWords {
    todo!()
}

/// The sentences of `text`, each ending at a `.`, `!` or `?` that white space follows, with the white space between them dropped.
fn sentences(text: &CitedText<FindingCites>) -> Vec<CitedText<FindingCites>> {
    todo!()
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
        todo!()
    }

    #[test]
    fn diagnostic_closure_requires_the_matching_check_even_after_an_edit() {
        todo!()
    }

    #[test]
    fn concrete_edit_targets_survive_joins_and_round_trip_separately_from_prose() {
        todo!()
    }

    #[test]
    fn doc_behind_joins_each_section_once_and_caps_at_2_kb_after_second_cascade() {
        todo!()
    }

    #[test]
    fn rows_from_normalizes_tabs_and_line_breaks_so_opened_since_is_empty() {
        todo!()
    }
}
