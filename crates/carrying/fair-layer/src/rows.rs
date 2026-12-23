use std::str::FromStr;

use fair_base::{
    Cell, CitedText, DeclaredCode, FindingKind, InDeliverable, Located, NodeKey, RepoPath,
    SavedText, StatedAt, StatedFinding, StatedSubject, Unparsed, Unreadable, Word,
};
use fair_lang::{FindingCites, FindingWords};
use fair_ties::{CodeAt, CodeRole, Fallen, FileAt, Recorder, Tie, TieRole, TieRows, TiesEditing};

use crate::error::Laid;
use crate::{LayerError, LayerWords, RowRoles, StatedRow};

/// Where an open row sits, saved and sent as the text a brief shows it by.
#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, fair_base::Leaf, fair_base::SavedWord,
)]
pub enum RowAt {
    /// A design node.
    Node(NodeKey),
    /// A file's repository path.
    Path(RepoPath),
    /// No one node or path.
    Nothing,
}

impl RowAt {
    /// What marks a node's key in the text form, as the language's reader reads a key.
    const NODE: char = NodeKey::MARK;
    /// The text of no one place.
    const NOTHING: &'static str = ".";

    /// The path, when it is one.
    #[must_use]
    pub fn path(&self) -> Option<&RepoPath> {
        match self {
            RowAt::Path(path) => Some(path),
            RowAt::Node(_) | RowAt::Nothing => None,
        }
    }

    /// The node, when it is one.
    #[must_use]
    pub fn node(&self) -> Option<NodeKey> {
        match self {
            RowAt::Node(key) => Some(*key),
            RowAt::Path(_) | RowAt::Nothing => None,
        }
    }
}

/// The text a place spells, as its `FromStr` reads it.
impl fair_base::Word for RowAt {
    fn word(&self) -> impl std::fmt::Display + '_ {
        std::fmt::from_fn(move |f| match self {
            RowAt::Node(key) => write!(f, "{}{}", RowAt::NODE, key.word()),
            RowAt::Path(path) => f.write_str(path.as_str()),
            RowAt::Nothing => f.write_str(RowAt::NOTHING),
        })
    }
}

/// The place a text spells: `^` and a key, `.`, or a path.
impl FromStr for RowAt {
    type Err = Unparsed;

    fn from_str(text: &str) -> Result<RowAt, Unparsed> {
        let refused = || Unparsed::new("row's place", text);
        let trimmed = text.trim();
        if trimmed == RowAt::NOTHING {
            return Ok(RowAt::Nothing);
        }
        match trimmed.strip_prefix(RowAt::NODE) {
            Some(key) => key.parse().map(RowAt::Node).map_err(|_| refused()),
            None => RepoPath::written(trimmed)
                .map(RowAt::Path)
                .map_err(|_| refused()),
        }
    }
}

/// How a repeat of a row's key joins the open row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Joins {
    /// The repeat replaces the open row.
    Never,
    /// Someone wrote its text, so the repeat's text and suggestion join the open row's.
    Whole,
    /// The repeat's text replaces the open row's, and its suggestion joins the open row's, as an edit still owed stays ahead of a new one.
    Suggestion,
}

/// What a closed row of a kind needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WrittenOver {
    /// A land that writes its place does not close it.
    Never,
    /// A land that writes its place closes it.
    Always,
    /// Only the run whose key names it closes it.
    Applied,
}

/// When a reviewer of a range sees a row of a kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seen {
    /// By its place alone.
    ByPlace,
    /// Always.
    Always,
    /// When it is about no one place.
    AboutNoPlace,
}

/// The head of a row kind's cause in `.fair/findings`: not empty and holding no ASCII white space, built at compile time through [`fair_base::fixed!`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RowHead(pub(crate) &'static str);

/// Whether `text` is a valid row head: not empty and holding no ASCII white space.
const fn is_row_head(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at].is_ascii_whitespace() {
            return false;
        }
        at += 1;
    }
    !bytes.is_empty()
}

impl RowHead {
    /// The head `text`, built at compile time through [`fair_base::fixed!`].
    #[doc(hidden)]
    #[must_use]
    pub const fn __fixed(text: &'static str) -> RowHead {
        assert!(
            is_row_head(text),
            "a fixed row head is not empty and holds no white space"
        );
        RowHead(text)
    }
}

impl std::fmt::Display for RowHead {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl fair_base::Word for RowHead {
    fn word(&self) -> impl std::fmt::Display + '_ {
        self.0
    }
}

impl Seen {
    /// Whether a row of this visibility at `at` is shown for a range that touches the nodes matching `at_node` and files matching `at_path`.
    #[must_use]
    pub fn shown_for(
        self,
        at: &RowAt,
        at_node: impl FnOnce(NodeKey) -> bool,
        at_path: impl FnOnce(&RepoPath) -> bool,
    ) -> bool {
        match self {
            Seen::Always => true,
            Seen::AboutNoPlace => match at {
                RowAt::Nothing => true,
                RowAt::Node(key) => at_node(*key),
                RowAt::Path(path) => at_path(path),
            },
            Seen::ByPlace => match at {
                RowAt::Nothing => false,
                RowAt::Node(key) => at_node(*key),
                RowAt::Path(path) => at_path(path),
            },
        }
    }
}

/// A kind of row: the head its cause starts with in the rows file, and how such a row closes. The engine declares its own, each target its kinds', and the host the rows it raises.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each bool is one yes-or-no question the rows ask of a kind"
)]
pub struct RowKind {
    /// The head of its cause, unique among the kinds in use, such as `unrealized`.
    pub head: RowHead,
    /// The layer that notes it works it out again with [`crate::Layer::noted`], so a recheck that no longer finds it closes it.
    pub rechecked: bool,
    /// A land opens each row of this kind its layer notes of the landed commit and did not note before the change, when an import of that layer lands in it or a row of the kind is open.
    pub land_opens: bool,
    /// How a repeat of its key joins it.
    pub joins: Joins,
    /// When a land that writes its place closes it.
    pub written_over: WrittenOver,
    /// A worker's judgement can close it, unless it is major.
    pub worker_judges: bool,
    /// A reviewer can close it, unless it is major.
    pub reviewer_closes: bool,
    /// When a reviewer of a range sees it.
    pub seen: Seen,
}

/// A person reads a kind of row by its head, as the rows file writes it.
impl std::fmt::Display for RowKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.head.fmt(f)
    }
}

/// A row a layer or the engine opens: where it sits, its kind and detail, and what is open. Made by [`Noted::new`], with a detail and a suggested edit given by method.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Noted {
    at: RowAt,
    kind: &'static RowKind,
    detail: SavedText,
    finding: FindingKind,
    text: LayerWords,
    suggested: LayerWords,
}

impl Noted {
    /// A row of `kind` at `at`, a finding of the sort `finding`, saying what is open in `text`, by its teller, with no detail and no edit suggested.
    #[must_use]
    pub fn new(kind: &'static RowKind, at: RowAt, finding: FindingKind, text: LayerWords) -> Noted {
        Noted {
            at,
            kind,
            detail: SavedText::default(),
            finding,
            suggested: text.retold(CitedText::new()),
            text,
        }
    }

    /// It with `detail` as the cause's detail after the kind's head, which keys a repeat of it.
    #[must_use]
    pub fn detailed(self, detail: &impl Word) -> Noted {
        Noted {
            detail: SavedText::of(detail),
            ..self
        }
    }

    /// It with `suggested`, an edit that would close it, by the teller of its text.
    #[must_use]
    pub fn suggesting(self, suggested: CitedText<FindingCites>) -> Noted {
        Noted {
            suggested: self.text.retold(suggested),
            ..self
        }
    }

    /// Where it sits.
    #[must_use]
    pub fn at(&self) -> &RowAt {
        &self.at
    }

    /// Its kind.
    #[must_use]
    pub fn kind(&self) -> &'static RowKind {
        self.kind
    }

    /// The cause's detail after the kind's head, empty when none.
    #[must_use]
    pub fn detail(&self) -> &SavedText {
        &self.detail
    }

    /// What sort of finding it is.
    #[must_use]
    pub fn finding(&self) -> FindingKind {
        self.finding
    }

    /// What is open, by its teller.
    #[must_use]
    pub fn text(&self) -> &LayerWords {
        &self.text
    }

    /// The edit that would close it, empty when none, by the teller of its text.
    #[must_use]
    pub fn suggested(&self) -> &LayerWords {
        &self.suggested
    }
}

/// A change of rows under way, written through the contract alone. It reads as the table with the change applied.
pub(crate) trait EditsRows {
    /// Writes `tie` in place of the row of its link, ahead of its code where its role follows code, by [`TiesEditing::tie_ahead`].
    fn tie_ahead(&mut self, tie: Tie) -> Result<Result<(), Fallen>, Unreadable>;
    /// Removes the row that says `tie`'s link.
    fn untie(&mut self, tie: &Tie) -> bool;
    /// Places the page rows of `page` from `pages`, following `headings`, by [`TiesEditing::place_pages`].
    fn place_pages(
        &mut self,
        page: NodeKey,
        pages: &[(NodeKey, Cell)],
        headings: Option<&[Cell]>,
    ) -> bool;
    /// The page rows of `page`, as the change leaves the table.
    fn pages_of(&self, page: NodeKey) -> Vec<(NodeKey, &Cell)>;
}

impl EditsRows for TiesEditing<'_> {
    fn tie_ahead(&mut self, tie: Tie) -> Result<Result<(), Fallen>, Unreadable> {
        TiesEditing::tie_ahead(self, tie)
    }

    fn untie(&mut self, tie: &Tie) -> bool {
        TiesEditing::untie(self, tie)
    }

    fn place_pages(
        &mut self,
        page: NodeKey,
        pages: &[(NodeKey, Cell)],
        headings: Option<&[Cell]>,
    ) -> bool {
        TiesEditing::place_pages(self, page, pages, headings)
    }

    fn pages_of(&self, page: NodeKey) -> Vec<(NodeKey, &Cell)> {
        TieRows::pages_of(self, page).collect()
    }
}

/// The change of the ties table a position writes, bound to its deliverable and to the roles its layer writes or judges: a code row names a file under the deliverable's own folder ([`InDeliverable`]), a page row its own page, and a row of a role the layer may not write is refused. It reads as the table with the change applied, the rows a position sees ([`crate::Over::rows`]). Only the engine's face makes one, over the project the position writes for.
///
/// A path from the top is no file a row names:
///
/// ```compile_fail,E0308
/// fn row(rows: &mut fair_layer::TiesOf<'_>, node: fair_base::NodeKey, top: fair_base::RepoPath) {
///     let _ = rows.code(node, fair_ties::CodeRole::CARRIES, top, None);
/// }
/// ```
pub struct TiesOf<'w> {
    editing: &'w mut (dyn EditsRows + 'w),
    deliverable: NodeKey,
    roles: &'w RowRoles,
}

impl<'w> TiesOf<'w> {
    /// The change `editing`, bound to `deliverable` and `roles`.
    pub(crate) fn new(
        editing: &'w mut (dyn EditsRows + 'w),
        deliverable: NodeKey,
        roles: &'w RowRoles,
    ) -> TiesOf<'w> {
        TiesOf {
            editing,
            deliverable,
            roles,
        }
    }

    /// The deliverable it is bound to.
    pub(crate) fn deliverable(&self) -> NodeKey {
        self.deliverable
    }

    /// Refuses `role` unless the layer writes or judges it: the one write bound of the change.
    fn may(&self, role: TieRole) -> Result<(), LayerError> {
        if self.roles.may_write(role) {
            Ok(())
        } else {
            Err(LayerError(Laid::Unwritable(role)))
        }
    }

    /// The layer's own row of `node` in the code role `role`, at `file` under the deliverable's folder, and its item: its role one the layer may write.
    fn row(
        &self,
        node: NodeKey,
        role: CodeRole,
        file: InDeliverable,
        item: Option<Cell>,
    ) -> Result<Tie, LayerError> {
        self.may(TieRole::code(role))?;
        let at = CodeAt {
            file: FileAt {
                deliverable: self.deliverable,
                path: file,
            },
            item,
        };
        Ok(Tie::code(node, role, at, Recorder::Host, None))
    }

    /// Ties `node` to the code at `file`, within the deliverable's folder, and its item `item` or the whole file, in `role`; a row of a role that follows code may name code a later task writes.
    ///
    /// # Errors
    /// The layer may not write rows of `role`, or a file the row reads does not read.
    pub fn code(
        &mut self,
        node: NodeKey,
        role: CodeRole,
        file: InDeliverable,
        item: Option<Cell>,
    ) -> Result<Result<(), Fallen>, LayerError> {
        let tie = self.row(node, role, file, item)?;
        Ok(self.editing.tie_ahead(tie)?)
    }

    /// Takes a row its worker stated, whole and as the worker's: writes a row it added, ahead of its code where its role follows code, and removes a row it said no longer holds.
    pub(crate) fn take_stated(
        &mut self,
        row: &StatedRow,
    ) -> Result<Result<(), Fallen>, LayerError> {
        if row.removes() {
            self.editing.untie(row.tie());
            return Ok(Ok(()));
        }
        Ok(self.editing.tie_ahead(row.tie().clone())?)
    }

    /// Removes the row that ties `node` to the code at `file`, within the deliverable's folder, and its item `item`, in `role`; whether the table held one.
    ///
    /// # Errors
    /// The layer may not write rows of `role`.
    pub fn untie_code(
        &mut self,
        node: NodeKey,
        role: CodeRole,
        file: InDeliverable,
        item: Option<Cell>,
    ) -> Result<bool, LayerError> {
        let tie = self.row(node, role, file, item)?;
        Ok(self.editing.untie(&tie))
    }

    /// Places the deliverable's page rows: makes them `pages`, each node and its section's heading, then follows each heading that is gone to one of `headings`, the page's headings as they now stand, where given; whether a row changed.
    ///
    /// # Errors
    /// The layer may not write page rows.
    pub fn place_pages(
        &mut self,
        pages: &[(NodeKey, Cell)],
        headings: Option<&[Cell]>,
    ) -> Result<bool, LayerError> {
        self.may(TieRole::PAGE)?;
        Ok(self.editing.place_pages(self.deliverable, pages, headings))
    }

    /// Ties `node` to the verification artifact at `file` (under this deliverable's folder) and optional case `item` with role `verifies`.
    ///
    /// # Errors
    /// The layer may not write `verifies` rows, or a file the row reads does not read.
    pub fn tie_verifies(
        &mut self,
        node: NodeKey,
        file: InDeliverable,
        item: Option<Cell>,
        reason: Option<Cell>,
    ) -> Result<Result<(), Fallen>, LayerError> {
        self.may(TieRole::VERIFIES)?;
        let tie = Tie::verifies(
            node,
            CodeAt {
                file: FileAt {
                    deliverable: self.deliverable,
                    path: file,
                },
                item,
            },
            Recorder::Host,
            reason,
        );
        Ok(self.editing.tie_ahead(tie)?)
    }

    /// The deliverable's page rows, each node with its heading, as the change leaves the table.
    #[must_use]
    pub fn pages(&self) -> Vec<(NodeKey, &Cell)> {
        self.editing.pages_of(self.deliverable)
    }
}

/// What a layer checks of its deliverable for the whole design check: each finding under a code its target declares. The engine places a finding stated with no place at the deliverable's own line.
pub struct Findings {
    at: Located,
    found: Vec<StatedFinding<FindingCites>>,
}

impl Findings {
    /// No finding yet, for the deliverable declared at `at`.
    pub(crate) fn new(at: Located) -> Findings {
        Findings {
            at,
            found: Vec::new(),
        }
    }

    /// A finding of `code` on the deliverable as a whole, at the line that declares it, saying `text`, the target's own words (`fair_base::said!`).
    pub fn finding(&mut self, code: &'static DeclaredCode, text: FindingWords) {
        let at = self.at.clone();
        self.finding_at(code, &at, text);
    }

    /// A finding of `code` on `subject` within the deliverable, at the line that declares it, saying `text`, the target's own words (`fair_base::said!`).
    pub fn finding_on(
        &mut self,
        code: &'static DeclaredCode,
        subject: StatedSubject,
        text: FindingWords,
    ) {
        let at = self.at.clone();
        self.finding_at_on(code, &at, subject, text);
    }

    /// A finding of `code` at the design place `at`, saying `text`: a layer states a finding at a design place it names.
    pub fn finding_at(&mut self, code: &'static DeclaredCode, at: &Located, text: FindingWords) {
        self.finding_at_on(code, at, StatedSubject::WHOLE, text);
    }

    /// A finding of `code` at the design place `at` about `subject`, saying `text`.
    pub fn finding_at_on(
        &mut self,
        code: &'static DeclaredCode,
        at: &Located,
        subject: StatedSubject,
        text: FindingWords,
    ) {
        self.found.push(StatedFinding::new(
            code,
            StatedAt::At(at.clone()),
            subject,
            text,
        ));
    }

    /// Each finding as stated.
    #[must_use]
    pub fn into_found(self) -> Vec<StatedFinding<FindingCites>> {
        self.found
    }
}
