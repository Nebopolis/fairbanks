use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::sync::{Arc, Mutex, PoisonError};

use fair_base::{
    CommitOrigin, DesignFile, EditKind, NodeKey, ObjectId, Rename, RepoPath, ShortHash, Tier,
};
use fair_lang::SameNode;
use fair_layer::engine::{EditBlobs, Revision, Stage, StatedUnit as _};
use fair_layer::{BriefText, Found, HandEdit, Noted, RowAt, UnitKey, Writes};

use crate::{CarryError, Carrying, DesignAccess, Engine, HandEdited, Model, Stands, StateFound};
use fair_project::{
    FileMode, Given, OnLine, ProjectAt, Repository, Snapshot, TreeFile, Unlanded, ViewCommit,
};
use fair_propagate::{CarryRecord, LayerUnit, Row, Rows, Works, kinds};
use fair_ties::{CodeRole, Moves, Tie, TieRole, TiesEdit};
use serde::{Deserialize, Serialize};

use crate::answered::Answered;
use crate::error::Carried;
use crate::same::{SaysSame, nodes_said, says_what_it_said};
use crate::slot::{ReadingSpan, Slot};
use crate::state::{EditOwes, StateFoundKind, StateRead};
use fair_run::DesignRun;

/// The commits past the tip the job did not land, read off the owner: the repository's unread commits, each with its message, and what the engine finds of them. Only [`Engine::span`] makes one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct UnreadSpan {
    pub(crate) from: ViewCommit,
    pub(crate) to: ViewCommit,
    pub(crate) past: Unlanded,
    pub(crate) gone: bool,
    pub(crate) cancels: bool,
}

impl UnreadSpan {
    /// The head it reads up to.
    pub(crate) fn to(&self) -> &ViewCommit {
        todo!()
    }

    /// The unread commits and what a rewrite left behind, as the repository reads them past the tip.
    pub(crate) fn unread(&self) -> &Unlanded {
        todo!()
    }

    /// Its commits, oldest first.
    fn commits(&self) -> Vec<OnLine> {
        todo!()
    }
}

/// One commit of a reading: the commit, where it comes from, and the paths it touched.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ReadingCommit {
    commit: OnLine,
    origin: CommitOrigin,
    touched: Vec<RepoPath>,
}

/// A reading taken: its commits and what it says of them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Reading {
    commits: Vec<ReadingCommit>,
    given: Given<OnLine>,
}

/// The routed layers' works at an edit's `from` commit, cached once per edit and shared across every copy of [`Taken`].
#[derive(Clone, Default)]
struct BeforeWorks(Arc<Mutex<BeforeCache>>);

#[derive(Default)]
struct BeforeCache {
    loaded: BTreeSet<fair_lang::LayerName>,
    works: Works,
}

impl std::fmt::Debug for BeforeWorks {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        todo!()
    }
}

impl PartialEq for BeforeWorks {
    fn eq(&self, _: &BeforeWorks) -> bool {
        todo!()
    }
}

impl Eq for BeforeWorks {}

/// The edit's readings, taken.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Taken {
    from: ViewCommit,
    /// The head the readings read up to, which the follow follows to.
    head: ViewCommit,
    readings: Vec<Reading>,
    /// The head its commits were followed to, once followed.
    followed: Option<ViewCommit>,
    /// The paths a finishing task settled.
    finished: BTreeSet<RepoPath>,
    /// What the engine's one follow of the edit's commits found of the rows of the followed head's table, which the input of every change the edit begins writes until they land; a restart follows them again to the same head.
    #[serde(skip)]
    moves: Moves,
    /// The files git found renamed in the edit's commits, which a task reads; a restart reads them again.
    #[serde(skip)]
    renamed: Vec<Rename>,
    /// Routed layers' works at `from`, read once per edit across follow, plan and restore.
    #[serde(skip)]
    before_works: BeforeWorks,
}

impl Taken {
    /// Only paths touched by unread commits have an origin. Any local touch makes the edit local.
    fn origins(&self) -> BTreeMap<&RepoPath, CommitOrigin> {
        todo!()
    }
}

/// The edit under way, as the state saves it; a span of it being read is the slot's.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Editing {
    /// No edit is under way.
    #[default]
    Clean,
    /// Its readings are taken.
    Taken(Box<Taken>),
}

impl Editing {
    /// The head its readings read up to, once taken.
    pub(crate) fn head(&self) -> Option<&ViewCommit> {
        todo!()
    }

    /// Its readings are taken and not yet followed.
    pub(crate) fn unfollowed(&self) -> bool {
        todo!()
    }

    /// Its readings are followed, or none are taken.
    pub(crate) fn followed(&self) -> bool {
        todo!()
    }

    /// The edit a restart resumes: followed commits are followed again to the head they were followed to.
    pub(crate) fn restored(self, repository: &Repository) -> Result<Editing, CarryError> {
        todo!()
    }

    /// What stands of it: the paths every commit that touched them came from upstream, the whole edit when every commit did, and the paths a finish settled.
    pub(crate) fn stands(&self) -> Stands {
        todo!()
    }

    /// `tree` with each row its commits moved written where the follow found its code went, in the change of rows opened over `tree`'s project, each only over the row it moved from ([`fair_ties::TiesEditing::move_rows`]): a landed move, a person's removal or re-point and a task's later word each leave the row as it stands, and so does a new place that does not stand there. Every change the edit begins writes it into its input.
    pub(crate) fn moved_rows<'r>(
        &self,
        tree: fair_project::Snapshot<'r>,
    ) -> Result<fair_project::Snapshot<'r>, CarryError> {
        todo!()
    }

    /// The person's edit of the ties table the edit's commits made, from its start to the head they were followed to; none before they are followed.
    pub(crate) fn rows_edited(&self, repository: &Repository) -> Result<TiesEdit, CarryError> {
        todo!()
    }

    /// What the follow of its commits found of the followed head's rows, once followed.
    pub(crate) fn moves(&self) -> &Moves {
        todo!()
    }

    /// The files git found renamed in its commits, once followed.
    pub(crate) fn renamed(&self) -> &[Rename] {
        todo!()
    }

    /// The commits of its readings, oldest first.
    pub(crate) fn taken(&self) -> Vec<OnLine> {
        todo!()
    }

    /// The commits of its readings a person made here, oldest first; upstream's are none of them.
    pub(crate) fn persons(&self) -> Vec<OnLine> {
        todo!()
    }

    /// The tip it was read from.
    pub(crate) fn from(&self) -> Option<&ViewCommit> {
        todo!()
    }

    /// The works at the edit's start commit for each planned layer routed by `rows`, cached once per edit across follow, plan and restore; none when no edit is taken or `rows` is empty.
    pub(crate) fn works_before(
        &self,
        engine: &Engine,
        repository: &Repository,
        rows: &TiesEdit,
        found: &Found,
    ) -> Result<Option<Works>, CarryError> {
        todo!()
    }

    /// The paths a finish settled join what stands.
    pub(crate) fn finish(&mut self, paths: impl IntoIterator<Item = RepoPath>) {
        todo!()
    }

    /// The commits it names.
    pub(crate) fn commits(&self, each: &mut dyn FnMut(&dyn fair_base::Parts<fair_base::ObjectId>)) {
        todo!()
    }

    /// What each reading taken says the edit means, in order.
    pub(crate) fn intents(&self) -> Vec<&fair_base::SentWords> {
        todo!()
    }

    /// The lines a land's message gives of its readings: for each, the origins and kinds it reads its commits as and its intent's first line, then its polish and one line per part it names.
    pub(crate) fn lines(&self) -> String {
        todo!()
    }
}

impl crate::state::Underway {
    /// Takes `readings` of the span from `from` to `head`. An edit begun from `from`, or one that still `owes` a change, takes them as more of itself from where it began, each new reading in place of an earlier one of its commits; else they begin a new edit.
    pub(crate) fn take(
        &mut self,
        (from, head): (ViewCommit, ViewCommit),
        readings: Vec<Reading>,
        owes: bool,
    ) {
        todo!()
    }
}

/// What reading a span asks next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SpanNext {
    /// A reader reads it, started from [`Carrying::reader_start`].
    Reader,
    /// Each commit reads as an earlier override said, so the readings are taken with no reader.
    Taken,
}

/// What a reader needs to read the span: its brief, its model and what its design tool lets it do, read off the owner. A reader has no layer's tools of its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReaderStart {
    brief: BriefText,
    model: Model,
    design: DesignAccess,
}

impl ReaderStart {
    /// The brief, which names the commits, the paths each touches, which default branches reach each, and the tools.
    #[must_use]
    pub fn brief(&self) -> &BriefText {
        todo!()
    }

    /// The model.
    #[must_use]
    pub fn model(&self) -> &Model {
        todo!()
    }
}

/// The reader of an edit, the engine's own role.
pub(crate) struct Reader;

impl Reader {
    /// How much reading an edit asks of a model.
    pub(crate) const TIER: Tier = Tier::LIGHT;
}

/// Why a reading was not kept, which the host tells the reader in the protocol's words.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ReadingRefused(pub(crate) ReadingRefusedKind);

/// Each reason a reading was not kept.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ReadingRefusedKind {
    /// It gives no kinds, while the span's commits change files.
    NoKinds,
    /// It names a commit the span does not hold.
    NotInSpan(OnLine),
}

/// A reading checked against the span and the design, read off the owner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CheckedReading {
    given: Given<OnLine>,
    commits: Vec<ReadingCommit>,
}

/// What following the edit's commits found, read off the owner: what they moved, what stands, the rows the follow opens and the hand edits it keeps, and the changes to try in order.
#[derive(Clone, Debug)]
pub(crate) struct Follow {
    /// Tie rows the commits lost, hand edits no layer carries back, each node whose rows of the ties table they moved and no layer judges, and the design check's new findings.
    opened: Vec<Row>,
    /// The hand edits no layer carries back, or that ask nothing of the design, each at the blob the follow read, which a rows commit records.
    kept: Vec<(RepoPath, Option<fair_base::BlobId>)>,
    /// What the commits left saying what it said.
    same: SaysSame,
    /// The fold of each node someone compared with its code whose rows do not show it yet.
    agreed: BTreeMap<NodeKey, ShortHash>,
    asks: EditOwes,
    moves: Moves,
    renamed: Vec<Rename>,
    head: ViewCommit,
    /// The findings the pages show at the head, from the head's design check, none where it gave no verdict.
    found: Option<crate::engine::Seen>,
}

/// The commit a follow read.
impl fair_base::Parts<ObjectId> for Follow {
    fn parts(&self, each: &mut dyn FnMut(ObjectId)) {
        todo!()
    }
}

/// Reading the edit under way.
impl Carrying {
    /// Moves the free slot, read so, to reading `span`. A commit an override names reads as it says; when every commit does, the readings are taken with no reader.
    pub(crate) fn read_span(&mut self, span: UnreadSpan) -> SpanNext {
        todo!()
    }

    /// The reader cannot return, or its reading is set aside: while a span is being read, it goes unread, and the slot frees, so the look reads it again.
    pub(crate) fn drop_reading(&mut self) {
        todo!()
    }

    /// Reopens the current reading for a fresh reader session, advancing the reading's host relaunch count when `by` is `None` or resetting it when a person chose relaunch. Leaves the slot untouched when it is not `Reading`, and preserves an already-returned reading waiting to be checked.
    pub(crate) fn relaunch_reading(&mut self, by: Option<fair_base::Speaker>) {
        todo!()
    }

    /// Drops the current reading for a person with `error`, marking `Look` at the current HEAD spent so the slot does not spin up another reader until HEAD moves or a person resumes, without pausing the job. Preserves an already-returned reading waiting to be checked.
    pub(crate) fn drop_reading_for_person(
        &mut self,
        error: Option<fair_base::SaidFailure<fair_lang::FindingCites>>,
        next: &mut crate::slot::Next,
    ) {
        todo!()
    }
}

impl StateRead<'_> {
    /// The span being read.
    fn span(&self) -> Result<&UnreadSpan, CarryError> {
        todo!()
    }

    /// What a reader of the span being read starts with, read off the owner from the state as it stands: one value the host runs, as for a task, and what the reader's brief reads.
    pub(crate) fn reader_start(&self, repository: &Repository) -> Result<ReaderStart, CarryError> {
        todo!()
    }

    /// The readings the host takes of the span being read with no reader, read off the owner: none unless every path its commits touch is a file of the design's text and the design, from the span's start to its end, changes only nodes that declare a deliverable at either end or says what it said, since such a commit leaves a reader nothing to judge. Each commit reads as its message says, every path it touches a technical change, from where its reach puts it.
    pub(crate) fn host_readings(
        &self,
        repository: &Repository,
    ) -> Result<Option<Vec<Reading>>, CarryError> {
        todo!()
    }

    /// Checks the reading the reader returned, which waits in the state, against the span off the owner; a refusal goes back to the reader.
    pub(crate) fn check_reading(
        &self,
        repository: &Repository,
    ) -> Result<Result<CheckedReading, ReadingRefused>, CarryError> {
        todo!()
    }
}

impl Carrying {
    /// What a reader of the span being read starts with, read off the owner from the state as it stands: one value the host runs, as for a task, and what the reader's brief reads.
    ///
    /// # Errors
    /// No span is being read, or the repository fails.
    pub fn reader_start(
        &self,
        _engine: &Engine,
        repository: &Repository,
    ) -> Result<ReaderStart, CarryError> {
        todo!()
    }

    /// The reading that waited in the state was refused, as its reader is told: it goes, and the reader reads again.
    pub(crate) fn reading_refused(&mut self) {
        todo!()
    }

    /// Takes a checked reading, read over the span being read: the edit's readings hold it with the paths its commits touch, and the slot frees.
    pub(crate) fn take_reading(&mut self, checked: CheckedReading) {
        todo!()
    }

    /// Takes `readings` over the span being read, a reader's or the host's own: the edit holds them, and the slot frees.
    pub(crate) fn take_readings(&mut self, readings: Vec<Reading>) {
        todo!()
    }

    /// Reads where the commit an override names stands, off the owner, which the override's move takes: under way or past the tip, or landed, with the outputs its edit's lands carried and the changes that carried it, newest first. With no commit, the override names each commit of the edit under way.
    ///
    /// # Errors
    /// Git fails.
    pub fn overriding(
        &self,
        repository: &Repository,
        commit: Option<OnLine>,
        given: Given<OnLine>,
    ) -> Result<OverrideRead, CarryError> {
        todo!()
    }

    /// Whether `commit` is of the edit under way: being read, or taken.
    fn under_way(&self, commit: &OnLine) -> bool {
        todo!()
    }

    /// Takes an override `read`, whose statement goes into the state at this move, which decides on the state as it stands whether its commit is under way: refused only while the land of the change that carries the edit runs. An override of the edit under way keeps what its commits read as whenever they come up, drops a reading of them and sets aside a change carrying them, so the next look reads or carries them as it says. An override of a landed commit that makes it stand runs nothing and names the changes to undo; else it runs the landed edit's outputs again, with the override as its direction. Any other commit reads so when a look reaches it.
    pub(crate) fn override_reading(
        &mut self,
        next: &mut crate::slot::Next,
        read: OverrideRead,
    ) -> Result<crate::slot::Overrode, (Box<OverrideRead>, StateFound)> {
        todo!()
    }

    /// Keeps `given` as what each of `commits` reads as, and each other commit of the edit under way as its reading says.
    fn keep_override(&mut self, commits: Vec<OnLine>, given: &Given<OnLine>) {
        todo!()
    }

    /// The edit under way ends clean, as its last change landed or its last ask planned nothing, and the overrides of the commits it took go, as no span past its end reads them again.
    pub(crate) fn edit_ended(&mut self) {
        todo!()
    }
}

impl StateRead<'_> {
    /// What the edit's commits did at `head`, read off the owner: what they moved, by the engine's one follow of the head's table, each row of which it could not place the row's judge words, or the engine; a row for each finding of the head's design check, which `checks` keeps or runs, that no row holds; what stands; the hand edits each layer takes back or keeps with a row; and the design edits to carry on, the rows of the ties table they wrote and removed among them, which the units of each row's judge that read its node carry back, and of which no such unit reads each node opens a row. The edit owes one forward carry whenever it moved rows, edited the design or the table, or owes a back.
    ///
    /// # Errors
    /// Git or a layer fails, the head's design check gives no verdict, or no readings are taken.
    pub(crate) fn follow(
        &self,
        engine: &Engine,
        repository: &Repository,
        (head, design): (&ViewCommit, &DesignRun),
    ) -> Result<Follow, CarryError> {
        todo!()
    }
}

/// What the follow makes of the hand edits.
#[derive(Default)]
struct Edits {
    /// Those a layer carries back.
    back: Vec<HandEdited>,
    /// Each output taken away that is written again as it was carried.
    fresh: BTreeMap<RepoPath, TreeFile>,
    /// Those that count as carried as they stand.
    kept: Vec<(RepoPath, Option<fair_base::BlobId>)>,
    /// The rows of those no layer carries back.
    opened: Vec<Row>,
}

/// What a follow reads a hand edit against.
struct HandEdits<'f> {
    repository: &'f Repository,
    before: &'f Snapshot<'f>,
    at: &'f Revision<'f>,
    works: &'f Works,
    record: &'f CarryRecord,
    /// Where the edit began.
    from: &'f ViewCommit,
    answered: &'f Answered<'f>,
}

impl HandEdits<'_> {
    /// Adds to `left` what becomes of `path`, which the edit's commits left as `file`, from where `origin` says they come; nothing for a path no unit writes, or one that stands as it was carried.
    fn read(
        &self,
        (path, file): (&RepoPath, Option<&TreeFile>),
        origin: Option<CommitOrigin>,
        left: &mut Edits,
    ) -> Result<(), CarryError> {
        todo!()
    }
}

/// What the edit from `before` to `after`, each with the findings its pages show, left saying what it said, `nodes` being what is left of what each node it changed said: its nodes; and each unit it made or whose inputs it moved, and asks nothing of. Where it changed the design's text `alone` and left all of it so, that is every unit it did not make, whatever of that text its layer reads. Else it is each unit of a layer that ties code to nodes, where `answered` holds each node it derives from otherwise, and where someone compared each node of a unit it made.
fn left_same(
    engine: &Engine,
    (before, held): (ProjectAt<'_>, &Found),
    (after, shows): (ProjectAt<'_>, &Found),
    (nodes, answered): (Vec<SameNode>, &Answered<'_>),
    alone: bool,
) -> Result<SaysSame, CarryError> {
    todo!()
}

/// Whether `path` is a file of the design's text.
fn is_design_text(path: &RepoPath) -> bool {
    todo!()
}

/// Whether an edit has derived writes or changed a path that a unit watches.
fn triggers_writes(
    engine: &Engine,
    at: &Revision<'_>,
    works: &Works,
    changed: &[RepoPath],
) -> bool {
    todo!()
}

/// The keys of the rows of `ties` whose `lost-row` row, by its kind in `row_kinds`, `open` holds.
pub(crate) fn lost_ties(
    open: &Rows,
    ties: &fair_ties::TiesAt,
    row_kinds: &crate::RowKinds,
) -> BTreeSet<fair_base::RowKey> {
    todo!()
}

/// A row for each finding of the head's design check that `open` holds no row of, leaving out the `ties.gone` finding of each tie in `lost`, which already opens a `lost-row` row.
pub(crate) fn new_findings(
    design: &DesignRun,
    lost: &BTreeSet<fair_base::RowKey>,
    open: &Rows,
) -> Vec<Row> {
    todo!()
}

/// Whether the design changed between `before` and `after`, comparing newly added unnamed nodes by keyed whole where possible.
fn design_changed(before: &fair_lang::Design, after: &fair_lang::Design) -> bool {
    todo!()
}

impl Carrying {
    /// Takes what following found, read over taken readings not yet followed: the changes to try in order as the asks the edit owes, the rows it opens and the hand edits it keeps waiting for one rows commit, and the head it followed to as the tip.
    pub(crate) fn followed(&mut self, follow: Follow) {
        todo!()
    }
}

/// What an override of a commit's reading read of git, which the override's move takes with the state as it stands: the commit, the reading, and for a commit the tip reaches, what its edit's lands carried.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OverrideRead {
    commit: Option<OnLine>,
    given: Given<OnLine>,
    landed: Option<LandedEdit>,
}

/// A landed commit's edit: the outputs it and the lands that carried it changed, and those changes, newest first.
#[derive(Clone, Debug, PartialEq, Eq)]
struct LandedEdit {
    span: Vec<RepoPath>,
    carried_by: Vec<crate::ChangeId>,
}

/// The edit of `commit` as the tip `tip` holds it, when the tip reaches it: the paths it changed and those each landed change whose cause names it changed, and those changes, newest first; none for a commit past the tip.
fn landed_edit(
    repository: &Repository,
    commit: &OnLine,
    tip: &ViewCommit,
) -> Result<Option<LandedEdit>, CarryError> {
    todo!()
}

/// Only a unit already carried can claim a new file under its outputs.
fn addition_carries_back(
    at: &Revision<'_>,
    record: &CarryRecord,
    writers: &[(&Stage, &UnitKey)],
    path: &RepoPath,
) -> Result<bool, CarryError> {
    todo!()
}

/// Whether each layer of one of `writers` that carries an edit of its outputs back says that `edit` reaches no unit of it.
fn asks_nothing(
    at: &Revision<'_>,
    writers: &[(&Stage, &UnitKey)],
    edit: &HandEdit<'_>,
) -> Result<bool, CarryError> {
    todo!()
}

/// Whether a layer of one of `writers`, the units of `works` that write an edited output, carries the edit back: a layer with back steps, and for a removal, `kept` false, one whose word on the unit's outputs over `at` says the removal carries back, as the files there say which of the unit's other outputs stay.
fn writers_carry_back(
    at: &Revision<'_>,
    works: &Works,
    writers: &[(&Stage, &UnitKey)],
    kept: bool,
) -> Result<bool, CarryError> {
    todo!()
}

/// The digest of `tie`'s line, which keys a row about it.
pub(crate) fn tie_digest(tie: &Tie) -> fair_base::Digest {
    todo!()
}

/// The row the follow opens of `tie`, a row whose code the edit's commits moved with nothing to say for certain where.
fn lost_row(tie: &Tie) -> Row {
    todo!()
}

/// The row of a hand edit no layer carries back.
fn hand_edit_row(path: &RepoPath, upstream: bool, from: &ViewCommit) -> Row {
    todo!()
}

/// What a hand edit's row suggests.
const HAND_EDIT_SUGGESTED: &str = "Say the same in the design, or revert the commit.";

/// The row of `node`, or of the rows of no node for none, whose rows of the ties table a person edited and no unit of their judge carries back.
fn unjudged_row(node: Option<fair_base::NodeKey>, from: &ViewCommit) -> Row {
    todo!()
}
