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
use fair_ties::{CodeRole, Moves, Tie, TieRole, TiesEdit, TiesTable};
use serde::{Deserialize, Serialize};

use crate::answered::Answered;
use crate::change::RowsJudged;
use crate::error::Carried;
use crate::left_out;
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
        &self.to
    }

    /// The unread commits and what a rewrite left behind, as the repository reads them past the tip.
    pub(crate) fn unread(&self) -> &Unlanded {
        &self.past
    }

    /// Its commits, oldest first.
    fn commits(&self) -> Vec<OnLine> {
        (self.past.commits.iter())
            .map(|logged| logged.commit.clone())
            .collect()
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
        f.write_str("BeforeWorks")
    }
}

impl PartialEq for BeforeWorks {
    fn eq(&self, _: &BeforeWorks) -> bool {
        true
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
        let mut origins = BTreeMap::new();
        for commit in self.readings.iter().flat_map(|reading| &reading.commits) {
            for path in &commit.touched {
                let origin = origins.entry(path).or_insert(commit.origin);
                if commit.origin.is_persons() {
                    *origin = commit.origin;
                }
            }
        }
        origins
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
        match self {
            Editing::Taken(taken) => Some(&taken.head),
            Editing::Clean => None,
        }
    }

    /// Its readings are taken and not yet followed.
    pub(crate) fn unfollowed(&self) -> bool {
        matches!(self, Editing::Taken(taken) if taken.followed.is_none())
    }

    /// Its readings are followed, or none are taken.
    pub(crate) fn followed(&self) -> bool {
        !self.unfollowed()
    }

    /// The edit a restart resumes: followed commits are followed again to the head they were followed to.
    pub(crate) fn restored(self, repository: &Repository) -> Result<Editing, CarryError> {
        match self {
            Editing::Taken(mut taken) => {
                if let Some(head) = &taken.followed {
                    let span = repository
                        .at(head)?
                        .followed_since(&repository.at(&taken.from)?)?;
                    taken.moves = span.moves().clone();
                    taken.renamed = span.renames().to_vec();
                }
                Ok(Editing::Taken(taken))
            }
            Editing::Clean => Ok(Editing::Clean),
        }
    }

    /// What stands of it: the paths every commit that touched them came from upstream, the whole edit when every commit did, and the paths a finish settled.
    pub(crate) fn stands(&self) -> Stands {
        let Editing::Taken(taken) = self else {
            return Stands::default();
        };
        let mut commits = taken.readings.iter().flat_map(|r| &r.commits).peekable();
        Stands {
            whole: commits.peek().is_some() && commits.all(|c| c.origin.stands()),
            paths: taken
                .origins()
                .into_iter()
                .filter(|(_, origin)| origin.stands())
                .map(|(path, _)| path.clone())
                .collect(),
        }
    }

    /// `tree` with each row its commits moved written where the follow found its code went, in the change of rows opened over `tree`'s project, each only over the row it moved from ([`fair_ties::TiesEditing::move_rows`]): a landed move, a person's removal or re-point and a task's later word each leave the row as it stands, and so does a new place that does not stand there. Every change the edit begins writes it into its input.
    pub(crate) fn moved_rows<'r>(
        &self,
        tree: fair_project::Snapshot<'r>,
    ) -> Result<fair_project::Snapshot<'r>, CarryError> {
        if !self.moves().has_moved() {
            return Ok(tree);
        }
        let by = crate::trees::WrittenBy::Engine;
        let (tree, ()) = crate::trees::wrote(&tree, by, |rows| {
            (rows.move_rows(self.moves())).map_err(crate::trees::unreadable)?;
            Ok((Writes::new(), ()))
        })?;
        Ok(tree)
    }

    /// The person's edit of the ties table the edit's commits made, from its start to the head they were followed to; none before they are followed.
    pub(crate) fn rows_edited(&self, repository: &Repository) -> Result<TiesEdit, CarryError> {
        let Editing::Taken(taken) = self else {
            return Ok(TiesEdit::new());
        };
        let Some(head) = &taken.followed else {
            return Ok(TiesEdit::new());
        };
        crate::trees::rows_since(&repository.at(head)?, &repository.at(&taken.from)?)
    }

    /// What the follow of its commits found of the followed head's rows, once followed.
    pub(crate) fn moves(&self) -> &Moves {
        static NOTHING: Moves = Moves::empty();
        match self {
            Editing::Taken(taken) => &taken.moves,
            Editing::Clean => &NOTHING,
        }
    }

    /// The files git found renamed in its commits, once followed.
    pub(crate) fn renamed(&self) -> &[Rename] {
        match self {
            Editing::Taken(taken) => &taken.renamed,
            Editing::Clean => &[],
        }
    }

    /// The commits of its readings, oldest first.
    pub(crate) fn taken(&self) -> Vec<OnLine> {
        match self {
            Editing::Taken(taken) => (taken.readings.iter())
                .flat_map(|reading| reading.commits.iter().map(|c| c.commit.clone()))
                .collect(),
            Editing::Clean => Vec::new(),
        }
    }

    /// The commits of its readings a person made here, oldest first; upstream's are none of them.
    pub(crate) fn persons(&self) -> Vec<OnLine> {
        match self {
            Editing::Taken(taken) => (taken.readings.iter())
                .flat_map(|reading| &reading.commits)
                .filter(|commit| commit.origin.is_persons())
                .map(|commit| commit.commit.clone())
                .collect(),
            Editing::Clean => Vec::new(),
        }
    }

    /// The tip it was read from.
    pub(crate) fn from(&self) -> Option<&ViewCommit> {
        match self {
            Editing::Clean => None,
            Editing::Taken(taken) => Some(&taken.from),
        }
    }

    /// The works at the edit's start commit for each planned layer routed by `rows`, cached once per edit across follow, plan and restore; none when no edit is taken or `rows` is empty.
    pub(crate) fn works_before(
        &self,
        engine: &Engine,
        repository: &Repository,
        rows: &TiesEdit,
        found: &Found,
    ) -> Result<Option<Works>, CarryError> {
        let Editing::Taken(taken) = self else {
            return Ok(None);
        };
        if rows.is_empty() {
            return Ok(None);
        }
        let roles: BTreeSet<fair_ties::TieRole> = rows.rows().map(Tie::role).collect();
        let needed = engine.routed_layers(&roles);
        if needed.is_empty() {
            return Ok(None);
        }
        let missing: BTreeSet<fair_lang::LayerName> = {
            let cache = taken
                .before_works
                .0
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if needed.is_subset(&cache.loaded) {
                return Ok(Some(cache.works.clone()));
            }
            needed.difference(&cache.loaded).cloned().collect()
        };
        let more = engine.works_before(repository, &taken.from, &missing, found)?;
        let mut cache = taken
            .before_works
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        for (stage, work) in more.iter() {
            if cache.works.get(stage).is_none() {
                cache.works.insert(stage.clone(), work.clone());
            }
        }
        cache.loaded.extend(missing);
        Ok(Some(cache.works.clone()))
    }

    /// The paths a finish settled join what stands.
    pub(crate) fn finish(&mut self, paths: impl IntoIterator<Item = RepoPath>) {
        if let Editing::Taken(taken) = self {
            taken.finished.extend(paths);
        }
    }

    /// The commits it names.
    pub(crate) fn commits(&self, each: &mut dyn FnMut(&dyn fair_base::Parts<fair_base::ObjectId>)) {
        match self {
            Editing::Clean => {}
            Editing::Taken(taken) => {
                each(&taken.from);
                each(&taken.head);
                if let Some(head) = &taken.followed {
                    each(head);
                }
            }
        }
    }

    /// What each reading taken says the edit means, in order.
    pub(crate) fn intents(&self) -> Vec<&fair_base::SentWords> {
        let Editing::Taken(taken) = self else {
            return Vec::new();
        };
        (taken.readings.iter())
            .map(|reading| &reading.given.intent)
            .collect()
    }

    /// The lines a land's message gives of its readings: for each, the origins and kinds it reads its commits as and its intent's first line, then its polish and one line per part it names.
    pub(crate) fn lines(&self) -> String {
        let Editing::Taken(taken) = self else {
            return String::new();
        };
        let mut out = String::new();
        for reading in &taken.readings {
            let mut read: Vec<String> = (reading.commits.iter())
                .map(|commit| commit.origin.to_string())
                .collect();
            read.sort_unstable();
            read.dedup();
            let mut kinds: Vec<String> = (reading.given.kinds.values())
                .map(ToString::to_string)
                .collect();
            kinds.sort_unstable();
            kinds.dedup();
            read.extend(kinds);
            let intent_text = reading.given.intent.to_string();
            let intent = intent_text.lines().next().unwrap_or_default();
            let _ = writeln!(out, "Read as {}: {intent}", read.join(", "));
            if !reading.given.polish.is_empty() {
                let _ = writeln!(out, "Polish: {}", reading.given.polish);
            }
            for part in &reading.given.parts {
                let _ = writeln!(out, "Part: {part}");
            }
        }
        out.trim_end().to_owned()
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
        let (from, mut kept, before_works) = match std::mem::take(&mut self.editing) {
            Editing::Taken(taken) if taken.from == from || owes => {
                (taken.from, taken.readings, taken.before_works)
            }
            Editing::Taken(_) | Editing::Clean => (from, Vec::new(), BeforeWorks::default()),
        };
        let read: BTreeSet<&OnLine> = (readings.iter())
            .flat_map(|reading| reading.commits.iter().map(|c| &c.commit))
            .collect();
        kept.retain(|reading| !reading.commits.iter().any(|c| read.contains(&c.commit)));
        kept.extend(readings);
        self.editing = Editing::Taken(Box::new(Taken {
            from,
            head,
            readings: kept,
            followed: None,
            finished: BTreeSet::new(),
            moves: Moves::default(),
            renamed: Vec::new(),
            before_works,
        }));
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
        &self.brief
    }

    /// The model.
    #[must_use]
    pub fn model(&self) -> &Model {
        &self.model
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
    /// The left-out rows of ties edits that wait for this host and ask nothing of it.
    took: Vec<fair_propagate::RowId>,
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
        each(self.head.id().object());
    }
}

/// Reading the edit under way.
impl Carrying {
    /// Moves the free slot, read so, to reading `span`. A commit an override names reads as it says; when every commit does, the readings are taken with no reader.
    pub(crate) fn read_span(&mut self, span: UnreadSpan) -> SpanNext {
        let commits = span.commits();
        let state = &mut self.state;
        let overridden: Option<Vec<Given<OnLine>>> = (!commits.is_empty())
            .then(|| {
                (commits.iter())
                    .map(|c| state.edit.overrides.get(c).cloned())
                    .collect()
            })
            .flatten();
        if let Some(given) = overridden {
            let mut readings: Vec<Reading> = Vec::new();
            for (commit, given) in commits.into_iter().zip(given) {
                let origin = given
                    .origins
                    .get(&commit)
                    .copied()
                    .unwrap_or(CommitOrigin::Here);
                readings.push(Reading {
                    commits: vec![ReadingCommit {
                        commit,
                        origin,
                        touched: given.kinds.keys().cloned().collect(),
                    }],
                    given,
                });
            }
            let owes = state.owed().owes_edit();
            let edit = state.edit.edit(&mut state.clock);
            edit.take((span.from.clone(), span.to.clone()), readings, owes);
            return SpanNext::Taken;
        }
        *state.slot.edit(&mut state.clock) = Slot::Reading(ReadingSpan {
            from: span.from.clone(),
            span: Some(Box::new(span)),
            opened: false,
            given: None,
            relaunches: 0,
            last_hand_back: None,
            sent_back: None,
        });
        SpanNext::Reader
    }

    /// The reader cannot return, or its reading is set aside: while a span is being read, it goes unread, and the slot frees, so the look reads it again.
    pub(crate) fn drop_reading(&mut self) {
        let state = &mut self.state;
        if matches!(*state.slot, Slot::Reading(_)) {
            *state.slot.edit(&mut state.clock) = Slot::Free;
        }
    }

    /// Reopens the current reading for a fresh reader session, advancing the reading's host relaunch count when `by` is `None` or resetting it when a person chose relaunch. Leaves the slot untouched when it is not `Reading`, and preserves an already-returned reading waiting to be checked.
    pub(crate) fn relaunch_reading(&mut self, by: Option<fair_base::Speaker>) {
        let needs_edit = match &*self.state.slot {
            Slot::Reading(reading) => reading.given.is_none() || reading.opened,
            _ => false,
        };
        if !needs_edit {
            return;
        }
        let state = &mut self.state;
        let slot = state.slot.edit(&mut state.clock);
        if let Slot::Reading(reading) = slot {
            if reading.given.is_some() {
                reading.opened = false;
            } else if reading.span.is_some() {
                reading.opened = false;
                reading.relaunches = if by.is_some() {
                    0
                } else {
                    reading.relaunches.saturating_add(1)
                };
            } else {
                *slot = Slot::Free;
            }
        }
    }

    /// Drops the current reading for a person with `error`, marking `Look` at the current HEAD spent so the slot does not spin up another reader until HEAD moves or a person resumes, without pausing the job. Preserves an already-returned reading waiting to be checked.
    pub(crate) fn drop_reading_for_person(
        &mut self,
        error: Option<fair_base::SaidFailure<fair_lang::FindingCites>>,
        next: &mut crate::slot::Next,
    ) {
        let Slot::Reading(reading) = &*self.state.slot else {
            return;
        };
        if reading.given.is_some() {
            if reading.opened {
                let state = &mut self.state;
                if let Slot::Reading(reading) = state.slot.edit(&mut state.clock) {
                    reading.opened = false;
                }
            }
            return;
        }
        self.drop_reading();
        if let Some(crate::Head::On(head)) = self.live.head.clone() {
            let key = crate::look::ReadKey::look(head);
            let at = self.version();
            let read = vec![
                crate::StateKey::Tip,
                crate::StateKey::Edit,
                crate::StateKey::Slot,
                crate::StateKey::Lands,
            ];
            self.live
                .spent
                .spend_dropped_reading(key, (at, read), self.live.head.as_ref());
        }
        if let Some(error) = error {
            next.say(crate::Said::Failed {
                read: fair_base::ReadKind::READER,
                error,
            });
        }
        next.say(crate::Said::ReadingDropped);
    }
}

impl StateRead<'_> {
    /// The span being read.
    fn span(&self) -> Result<&UnreadSpan, CarryError> {
        match self.slot() {
            Slot::Reading(ReadingSpan {
                span: Some(span), ..
            }) => Ok(span),
            _ => Err(CarryError(Carried::Nothing(StateFound(
                StateFoundKind::EditClean,
            )))),
        }
    }

    /// What a reader of the span being read starts with, read off the owner from the state as it stands: one value the host runs, as for a task, and what the reader's brief reads.
    pub(crate) fn reader_start(&self, repository: &Repository) -> Result<ReaderStart, CarryError> {
        let span = self.span()?;
        let commits = span.commits();
        let reach = repository.reach(&commits)?;
        let mut brief = BriefText::of_crate(fair_base::this_crate!());
        let mut text = fair_base::CitedText::from(&format!(
            "Read the edit these commits make past {}.\n",
            span.from
        ));
        for (logged, reach) in span.past.commits.iter().zip(&reach) {
            text = text.text(&format!(
                "- {} by {}: {}; touches ",
                logged.commit,
                logged.author,
                logged.message.subject()
            ));
            for (at, path) in repository.paths_of(&logged.commit)?.iter().enumerate() {
                if at > 0 {
                    text = text.text(", ");
                }
                text = text.cite(fair_base::Cited::from(path.clone()));
            }
            text = text.text(&format!("; {reach}.\n"));
        }
        brief.push(text);
        let model = Engine::reader_model(repository, &span.to)?;
        Ok(ReaderStart {
            brief,
            model,
            design: DesignAccess::Reads,
        })
    }

    /// The readings the host takes of the span being read with no reader, read off the owner: none unless every path its commits touch is a file of the design's text, or on a limited host one no unit of its works writes or watches, and the design, from the span's start to its end, changes only nodes that declare a deliverable at either end or says what it said, since such a commit leaves a reader nothing to judge. Each commit reads as its message says, every path it touches a technical change, from where its reach puts it.
    pub(crate) fn host_readings(
        &self,
        engine: &Engine,
        repository: &Repository,
    ) -> Result<Option<Vec<Reading>>, CarryError> {
        let span = self.span()?;
        if span.gone || span.past.commits.is_empty() {
            return Ok(None);
        }
        let mut touched = Vec::new();
        for logged in &span.past.commits {
            let paths = repository.paths_of(&logged.commit)?;
            if engine.active().is_none() && !paths.iter().all(is_design_text) {
                return Ok(None);
            }
            touched.push(paths);
        }
        // A revision that does not read leaves the span to a reader, as before.
        let (Ok(from), Ok(to)) = (repository.at(&span.from), repository.at(&span.to)) else {
            return Ok(None);
        };
        if engine.active().is_some() && self.works_reach(engine, (&from, &to), &touched) {
            return Ok(None);
        }
        let (Ok(from), Ok(to)) = (from.at(), to.at()) else {
            return Ok(None);
        };
        // A span that touches no file of the design's text, as a limited host's may, leaves the design as it was.
        if touched.iter().flatten().any(is_design_text)
            && !to.design().changes_only_deliverables(from.design())
            && !says_what_it_said(from.design(), (to.design(), to.ties()), || {
                nodes_said(from.design(), to.design())
            })
        {
            return Ok(None);
        }
        let reach = repository.reach(&span.commits())?;
        let readings = (span.past.commits.iter().zip(touched).zip(reach))
            .map(|((logged, touched), reach)| Reading {
                given: Given {
                    intent: logged.message.words(),
                    kinds: (touched.iter())
                        .map(|path| (path.clone(), EditKind::TechnicalChange))
                        .collect(),
                    ..Given::default()
                },
                commits: vec![ReadingCommit {
                    commit: logged.commit.clone(),
                    origin: reach.normal_origin(),
                    touched,
                }],
            })
            .collect();
        Ok(Some(readings))
    }

    /// Whether a unit of the engine's works at either end of a span writes or watches one of the `touched` paths that is no file of the design's text, or an end does not read, which leaves that unsaid.
    fn works_reach(
        &self,
        engine: &Engine,
        (from, to): (&fair_project::Snapshot<'_>, &fair_project::Snapshot<'_>),
        touched: &[Vec<RepoPath>],
    ) -> bool {
        [from, to].into_iter().any(|end| {
            let Ok(at) = end.at() else {
                return true;
            };
            let Ok(works) = Engine::works(&engine.read(at, self.found())) else {
                return true;
            };
            (touched.iter().flatten())
                .filter(|path| !is_design_text(path))
                .any(|path| {
                    works.iter().any(|(_, work)| {
                        work.units()
                            .values()
                            .any(|unit| unit.writes(path) || unit.stated().watched().contains(path))
                    })
                })
        })
    }

    /// Checks the reading the reader returned, which waits in the state, against the span off the owner; a refusal goes back to the reader.
    pub(crate) fn check_reading(
        &self,
        repository: &Repository,
    ) -> Result<Result<CheckedReading, ReadingRefused>, CarryError> {
        let _ = self.edit();
        let span = self.span()?;
        let given = (self.slot().given().cloned()).ok_or(CarryError(Carried::Nothing(
            StateFound(StateFoundKind::EditReading),
        )))?;
        let commits = span.commits();
        if given.kinds.is_empty() && !span.cancels && !commits.is_empty() {
            return Ok(Err(ReadingRefused(ReadingRefusedKind::NoKinds)));
        }
        for commit in given.origins.keys() {
            if !commits.contains(commit) {
                return Ok(Err(ReadingRefused(ReadingRefusedKind::NotInSpan(
                    commit.clone(),
                ))));
            }
        }
        let reach = repository.reach(&commits)?;
        let mut read = Vec::new();
        for (commit, reach) in commits.into_iter().zip(reach) {
            let normal = reach.normal_origin();
            let origin = given.origins.get(&commit).copied().unwrap_or(normal);
            let touched = repository.paths_of(&commit)?;
            read.push(ReadingCommit {
                commit,
                origin,
                touched,
            });
        }
        Ok(Ok(CheckedReading {
            given,
            commits: read,
        }))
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
        StateRead::new(&self.state).reader_start(repository)
    }

    /// Its reader handed `given` in, which waits to be checked while a span is being read, as the hand-back it counts.
    pub(crate) fn hand_reading(&mut self, given: Given<OnLine>) -> Option<crate::HandBack> {
        let state = &mut self.state;
        if !matches!(*state.slot, Slot::Reading(_)) {
            return None;
        }
        let Slot::Reading(reading) = state.slot.edit(&mut state.clock) else {
            return None;
        };
        let of = (reading.last_hand_back).map_or(crate::HandBack::FIRST, crate::HandBack::next);
        reading.last_hand_back = Some(of);
        reading.sent_back = None;
        reading.given = Some(Box::new(given));
        Some(of)
    }

    /// The reading that waited in the state was refused for `why`, as its reader is told: it goes, its number and reason are kept, and the reader reads again.
    pub(crate) fn reading_refused(&mut self, why: &ReadingRefused) -> Option<crate::HandBack> {
        let state = &mut self.state;
        let Slot::Reading(reading) = state.slot.edit(&mut state.clock) else {
            return None;
        };
        reading.given = None;
        reading.sent_back = reading.last_hand_back.map(|of| (of, why.clone()));
        reading.last_hand_back
    }

    /// The last refused reading of the span being read, as its reader is told.
    #[must_use]
    pub fn reading_sent_back(&self) -> Option<crate::Tell> {
        let Slot::Reading(reading) = &*self.state.slot else {
            return None;
        };
        let (of, why) = reading.sent_back.as_ref()?;
        Some(crate::Tell::Refused(crate::slot::RefusedReading {
            of: Some(*of),
            why: why.clone(),
        }))
    }

    /// Takes a checked reading, read over the span being read: the edit's readings hold it with the paths its commits touch, and the slot frees.
    pub(crate) fn take_reading(&mut self, checked: CheckedReading) {
        let CheckedReading { given, commits } = checked;
        self.take_readings(vec![Reading { commits, given }]);
    }

    /// Takes `readings` over the span being read, a reader's or the host's own: the edit holds them, and the slot frees.
    pub(crate) fn take_readings(&mut self, readings: Vec<Reading>) {
        let state = &mut self.state;
        let (from, head) = match &*state.slot {
            Slot::Reading(ReadingSpan {
                from,
                span: Some(span),
                ..
            }) => (from.clone(), span.to.clone()),
            _ => unreachable!("a reading's readout is taken over the span it read"),
        };
        let owes = state.owed().owes_edit();
        let edit = state.edit.edit(&mut state.clock);
        edit.take((from, head), readings, owes);
        *state.slot.edit(&mut state.clock) = Slot::Free;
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
        let landed = match (&commit, self.state.tip()) {
            (Some(commit), Some(tip)) => landed_edit(repository, commit, tip)?,
            _ => None,
        };
        Ok(OverrideRead {
            commit,
            given,
            landed,
        })
    }

    /// Whether `commit` is of the edit under way: being read, or taken.
    fn under_way(&self, commit: &OnLine) -> bool {
        let reads = match &*self.state.slot {
            Slot::Reading(reading) => {
                (reading.span.as_ref()).is_some_and(|span| span.commits().contains(commit))
            }
            _ => false,
        };
        reads || self.state.edit.editing.taken().contains(commit)
    }

    /// Takes an override `read`, whose statement goes into the state at this move, which decides on the state as it stands whether its commit is under way: refused only while the land of the change that carries the edit runs. An override of the edit under way keeps what its commits read as whenever they come up, drops a reading of them and sets aside a change carrying them, so the next look reads or carries them as it says. An override of a landed commit that makes it stand runs nothing and names the changes to undo; else it runs the landed edit's outputs again, with the override as its direction. Any other commit reads so when a look reaches it.
    pub(crate) fn override_reading(
        &mut self,
        next: &mut crate::slot::Next,
        read: OverrideRead,
    ) -> Result<crate::slot::Overrode, (Box<OverrideRead>, StateFound)> {
        let edit_runs = (self.in_slot()).is_some_and(|slot| slot.change.ask().carries_edit());
        let under_way = (read.commit.as_ref()).is_none_or(|commit| self.under_way(commit));
        if edit_runs && self.change_landing() && under_way {
            return Err((Box::new(read), StateFound(StateFoundKind::Landing)));
        }
        let OverrideRead {
            commit,
            given,
            landed,
        } = read;
        let landed = landed.filter(|_| !under_way);
        if let (Some(commit), Some(landed)) = (commit.clone(), landed) {
            if given.origins.get(&commit).is_some_and(CommitOrigin::stands) {
                return Ok(crate::slot::Overrode::Stands {
                    commit,
                    undo: landed.carried_by,
                });
            }
            let state = &mut self.state;
            let note = crate::RunNote::Asked(given.intent.clone());
            let run = crate::Rerun::again(landed.span, note);
            state.edit_owed().queue(run);
            return Ok(crate::slot::Overrode::RunsAgain { commit });
        }
        // With no commit named, the override is of the edit under way: the commits taken and those being read.
        let commits = if let Some(commit) = commit {
            vec![commit]
        } else {
            let mut commits = self.state.edit.editing.taken();
            if let Slot::Reading(reading) = &*self.state.slot {
                commits.extend(reading.span.iter().flat_map(|span| span.commits()));
            }
            if commits.is_empty() {
                return Err((
                    Box::new(OverrideRead {
                        commit: None,
                        given,
                        landed: None,
                    }),
                    StateFound(StateFoundKind::EditClean),
                ));
            }
            commits
        };
        let reads = match &*self.state.slot {
            Slot::Reading(reading) => (reading.span.as_ref())
                .is_some_and(|span| span.commits().iter().any(|c| commits.contains(c))),
            _ => false,
        };
        let taken = self.state.edit.editing.taken();
        let carries = edit_runs && taken.iter().any(|commit| commits.contains(commit));
        self.keep_override(commits, &given);
        if reads {
            let opened = matches!(&*self.state.slot, Slot::Reading(reading) if reading.opened);
            self.drop_reading();
            if opened {
                next.act(crate::slot::Action::Seat(crate::slot::SeatMove::Tell {
                    to: crate::slot::TaskHolder::Reader,
                    tell: crate::slot::Tell::Ended(crate::slot::TaskEnded::SetAside),
                }));
            }
            return Ok(crate::slot::Overrode::ReadingDropped);
        }
        if carries && let Some((change, seats)) = self.aside() {
            crate::slot::told(next, &seats, crate::slot::TaskEnded::SetAside);
            return Ok(crate::slot::Overrode::SetAside(change));
        }
        Ok(crate::slot::Overrode::ReadsSo)
    }

    /// Keeps `given` as what each of `commits` reads as, and each other commit of the edit under way as its reading says.
    fn keep_override(&mut self, commits: Vec<OnLine>, given: &Given<OnLine>) {
        let state = &mut self.state;
        let edit = state.edit.edit(&mut state.clock);
        if let Editing::Taken(taken) = &edit.editing {
            for reading in &taken.readings {
                for commit in &reading.commits {
                    (edit.overrides)
                        .entry(commit.commit.clone())
                        .or_insert_with(|| reading.given.clone());
                }
            }
        }
        // A taken reading of an overridden commit reads as the override says, and the edit is followed again.
        if let Editing::Taken(taken) = &mut edit.editing {
            let mut moved = false;
            let mut next_readings = Vec::with_capacity(taken.readings.len());
            for reading in std::mem::take(&mut taken.readings) {
                let any_overridden = reading
                    .commits
                    .iter()
                    .any(|commit| commits.contains(&commit.commit));
                if !any_overridden {
                    next_readings.push(reading);
                    continue;
                }
                moved = true;
                let mut kept_commits = Vec::new();
                let mut overridden_commits = Vec::new();
                for mut commit in reading.commits {
                    if commits.contains(&commit.commit) {
                        if let Some(&origin) = given.origins.get(&commit.commit) {
                            commit.origin = origin;
                        }
                        overridden_commits.push(commit);
                    } else {
                        kept_commits.push(commit);
                    }
                }
                if !kept_commits.is_empty() {
                    next_readings.push(Reading {
                        commits: kept_commits,
                        given: reading.given,
                    });
                }
                if !overridden_commits.is_empty() {
                    next_readings.push(Reading {
                        commits: overridden_commits,
                        given: given.clone(),
                    });
                }
            }
            taken.readings = next_readings;
            if moved {
                taken.followed = None;
            }
        }
        for commit in commits {
            edit.overrides.insert(commit, given.clone());
        }
    }

    /// The edit under way ends clean, as its last change landed or its last ask planned nothing, and the overrides of the commits it took go, as no span past its end reads them again.
    pub(crate) fn edit_ended(&mut self) {
        let state = &mut self.state;
        if matches!(state.edit.editing, Editing::Clean) {
            return;
        }
        let taken = state.edit.editing.taken();
        let edit = state.edit.edit(&mut state.clock);
        edit.overrides.retain(|commit, _| !taken.contains(commit));
        edit.editing = Editing::Clean;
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
        let edit = self.edit();
        let Editing::Taken(taken) = &edit.editing else {
            return Err(CarryError(Carried::Nothing(StateFound(
                StateFoundKind::EditClean,
            ))));
        };
        let origins = taken.origins();
        let (before, after) = (repository.at(&taken.from)?, repository.at(head)?);
        let span = after.followed_since(&before)?;
        let changed: Vec<RepoPath> = span.diff().keys().cloned().collect();
        let found = self.found();
        let (before_at, after_at) = (before.at()?, engine.read(after.at()?, found));
        let (open, rows) = (
            Rows::at(&after)?.rows,
            crate::trees::rows_since(&after, &before)?,
        );
        let mut works = Engine::works(&after_at)?;
        if let Some(was) = edit
            .editing
            .works_before(engine, repository, &rows, found)?
        {
            works.read_before(&was);
        }
        let nodes = nodes_said(before_at.design(), after_at.at().design());
        let answered =
            Answered::of(before.at()?, after.at()?, &nodes).map_err(crate::trees::unreadable)?;
        let moves = span.moves().clone();
        let lost: BTreeSet<fair_base::RowKey> = moves.asked.iter().map(Tie::row_key).collect();
        let mut opened: Vec<Row> = moves.asked.iter().map(lost_row).collect();
        opened.extend(new_findings(design, &lost, &open));
        let record = CarryRecord::at(&after, engine.layers())?;
        let all = engine.active().map(|_| engine.whole());
        let whole = match &all {
            Some(all) => Some(whole_read(
                all,
                repository,
                &taken.from,
                (&after, found),
                &rows,
            )?),
            None => None,
        };
        let edits = HandEdits {
            whole: whole.as_ref().map(|(at, works)| (at, works)),
            repository,
            before: &before,
            at: &after_at,
            works: &works,
            record: &record,
            from: &taken.from,
            answered: &answered,
        };
        let mut left = Edits::default();
        for (path, file) in span.diff() {
            edits.read((path, file.as_ref()), origins.get(path).copied(), &mut left)?;
        }
        opened.extend(left.opened);
        let whole_works = whole.as_ref().map(|(_, works)| works);
        let ties = TiesRead {
            engine,
            works: &works,
            whole: whole_works,
            at: after_at.at(),
            answered: &answered,
            from: &taken.from,
        };
        let (judged, took) = ties.read(&rows, before.ties()?, &open, &mut opened);
        let back_rows = !rows.is_empty() && !judged.units.is_empty();
        let carry = design_changed(before_at.design(), after_at.at().design())
            || !rows.is_empty()
            || moves.has_moved()
            || triggers_writes(engine, &after_at, &works, &changed);
        let asks = EditOwes::of_follow(left.fresh, left.back, back_rows, carry);
        let seen = engine.found_of(after_at.at().design(), &after, || Some(design.clone()));
        let shows = seen.as_ref().map_or(found, |seen| &seen.found);
        let alone = changed.iter().all(is_design_text);
        let same = left_same(
            engine,
            (before.at()?, found),
            (after.at()?, shows),
            (nodes, &answered),
            alone,
        )?;
        Ok(Follow {
            opened,
            took,
            kept: left.kept,
            same,
            asks,
            agreed: answered.compared().unstamped(),
            moves,
            renamed: span.renames().to_vec(),
            head: head.clone(),
            found: seen,
        })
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

/// The project at `after` as `all`, the whole engine of a limited host, reads it, with its works, those that `rows` reached at `from` among them.
fn whole_read<'a>(
    all: &'a Engine,
    repository: &Repository,
    from: &ViewCommit,
    (after, found): (&'a Snapshot<'_>, &'a Found),
    rows: &TiesEdit,
) -> Result<(Revision<'a>, Works), CarryError> {
    let at = all.read(after.at()?, found);
    let mut works = Engine::works(&at)?;
    if !rows.is_empty() {
        let routed = all.routed_layers(&rows.rows().map(Tie::role).collect());
        works.read_before(&all.works_before(repository, from, &routed, found)?);
    }
    Ok((at, works))
}

/// What a follow reads an edit of the ties table against.
struct TiesRead<'f> {
    engine: &'f Engine,
    works: &'f Works,
    /// The works of the whole engine, on a limited host.
    whole: Option<&'f Works>,
    at: &'f ProjectAt<'f>,
    answered: &'f Answered<'f>,
    /// Where the edit began.
    from: &'f ViewCommit,
}

impl TiesRead<'_> {
    /// Who judges `rows`, which the edit's commits wrote and removed of the table `was`, and each row of `open` that waited for this host to read them and asks nothing of it; adds to `opened` a row for each node that no layer judges, or that one a limited host leaves out does.
    fn read(
        &self,
        rows: &TiesEdit,
        was: &TiesTable,
        open: &Rows,
        opened: &mut Vec<Row>,
    ) -> (RowsJudged, Vec<fair_propagate::RowId>) {
        let compared = self.answered.compared();
        let design = self.at.design();
        let judged = RowsJudged::of(self.works, rows, self.at, compared);
        let unjudged: BTreeSet<_> = match self.whole {
            None => judged.unjudged.clone(),
            Some(all) => {
                let by_all = RowsJudged::of(all, rows, self.at, compared);
                opened.extend(
                    (by_all.pairs.iter())
                        .filter(|(deliverable, _)| !self.engine.works_on(design, *deliverable))
                        .map(|(deliverable, node)| {
                            left_out::ties_row(*node, *deliverable, self.from, was)
                        }),
                );
                // The host's own works and the whole engine's must both leave a node unjudged.
                (judged.unjudged.intersection(&by_all.unjudged).copied()).collect()
            }
        };
        opened.extend((unjudged.iter()).map(|node| unjudged_row(*node, self.from)));
        let took = left_out::of_ties(self.engine, design, open, rows)
            .into_iter()
            .filter(|(_, node, deliverable)| !judged.pairs.contains(&(*deliverable, *node)))
            .map(|(id, _, _)| id)
            .collect();
        (judged, took)
    }
}

/// What a follow reads a hand edit against.
struct HandEdits<'f> {
    repository: &'f Repository,
    before: &'f Snapshot<'f>,
    at: &'f Revision<'f>,
    works: &'f Works,
    record: &'f CarryRecord,
    /// The project as the whole engine reads it, with its works, on a limited host.
    whole: Option<(&'f Revision<'f>, &'f Works)>,
    /// Where the edit began.
    from: &'f ViewCommit,
    answered: &'f Answered<'f>,
}

impl HandEdits<'_> {
    /// Adds to `left` what becomes of `path`, which the edit's commits left as `file`, from where `origin` says they come; nothing for a path that stands as it was carried, or that no unit writes but for the row of one a limited host leaves out.
    fn read(
        &self,
        (path, file): (&RepoPath, Option<&TreeFile>),
        origin: Option<CommitOrigin>,
        left: &mut Edits,
    ) -> Result<(), CarryError> {
        let carried = self.record.outputs().get(path);
        let now = file.map(|file| file.blob.clone());
        if now.as_ref() == carried.map(fair_propagate::CarriedOutput::blob) {
            return Ok(());
        }
        let writers = self.works.writers(path);
        let Some((first, _)) = writers.first() else {
            if let Some((at, works)) = self.whole {
                let writers = works.writers(path);
                // The record keeps the carried blob, so a host that works on the output still finds the edit.
                let waits = match carried {
                    Some(_) => file.is_none() || !stands(&writers, origin),
                    None => self.adds(at, &writers, (path, file), origin)?,
                };
                if waits {
                    let owners: BTreeSet<NodeKey> =
                        writers.iter().map(|(stage, _)| stage.deliverable).collect();
                    (left.opened).extend(
                        (owners.iter()).map(|key| left_out::file_row(path, *key, self.from)),
                    );
                }
            }
            return Ok(());
        };
        let upstream = origin.is_some_and(|origin| origin.stands());
        let stands = stands(&writers, origin);
        let blobs = if let Some(carried) = carried {
            let was = carried.blob().clone();
            if !writers_carry_back(self.at, self.works, &writers, now.is_some())? || stands {
                if now.is_none() {
                    let mode = (self.before.file(path)?).map_or(FileMode::File, |file| file.mode);
                    left.fresh
                        .insert(path.clone(), TreeFile { mode, blob: was });
                } else if !stands {
                    left.opened.push(hand_edit_row(path, upstream, self.from));
                    left.kept.push((path.clone(), now));
                }
                return Ok(());
            }
            EditBlobs::Recorded {
                was,
                now: now.clone(),
            }
        } else if let Some(file) = file
            && self.adds(self.at, &writers, (path, Some(file)), origin)?
        {
            EditBlobs::Added {
                now: file.blob.clone(),
            }
        } else {
            return Ok(());
        };
        let edit = HandEdited {
            path: path.clone(),
            blobs,
            origin: origin.unwrap_or(CommitOrigin::Here),
        };
        let hand = edit.hand(self.repository);
        let failed = |e| CarryError(Carried::Layer(first.layer.name().clone(), e));
        if asks_nothing(self.at, &writers, &hand)? || self.answered.code(&hand).map_err(failed)? {
            // It asks nothing of the design, so it counts as carried.
            left.kept.push((path.clone(), now));
        } else {
            left.back.push(edit);
        }
        Ok(())
    }

    /// Whether `file`, from where `origin` says it comes, is new at `path` and one that a layer of `writers`, which `at` reads, carries back.
    fn adds(
        &self,
        at: &Revision<'_>,
        writers: &[(&Stage, &UnitKey)],
        (path, file): (&RepoPath, Option<&TreeFile>),
        origin: Option<CommitOrigin>,
    ) -> Result<bool, CarryError> {
        Ok(file.is_some_and(|file| !file.mode.is_symlink())
            && origin.is_some()
            && !stands(writers, origin)
            && self.before.blob(path)?.is_none()
            && addition_carries_back(at, self.record, writers, path)?)
    }
}

/// Whether an edit from where `origin` says stands as upstream made it, by a layer of `writers`.
fn stands(writers: &[(&Stage, &UnitKey)], origin: Option<CommitOrigin>) -> bool {
    origin.is_some_and(|origin| origin.stands())
        && (writers.iter()).any(|(stage, _)| stage.layer.facts().stands_with_edit)
}

/// What the edit from `before` to `after`, each with the findings its pages show, left saying what it said, `nodes` being what is left of what each node it changed said: its nodes; and each unit it made or whose inputs it moved, and asks nothing of. Where it changed the design's text `alone` and left all of it so, that is every unit it did not make, whatever of that text its layer reads. Else it is each unit of a layer that ties code to nodes, where `answered` holds each node it derives from otherwise, and where someone compared each node of a unit it made.
fn left_same(
    engine: &Engine,
    (before, held): (ProjectAt<'_>, &Found),
    (after, shows): (ProjectAt<'_>, &Found),
    (nodes, answered): (Vec<SameNode>, &Answered<'_>),
    alone: bool,
) -> Result<SaysSame, CarryError> {
    let (before, after) = (engine.read(before, held), engine.read(after, shows));
    let (was, now) = (before.at(), after.at());
    let same = SaysSame::of(&nodes, was.design(), now.design());
    if nodes.is_empty() {
        return Ok(same);
    }
    let all = alone && says_what_it_said(was.design(), (now.design(), now.ties()), || nodes);
    let (was_works, now_works) = (Engine::works(&before)?, Engine::works(&after)?);
    let ties = [CodeRole::CARRIES, CodeRole::PLACES].map(TieRole::code);
    same.with_units(&was_works, &now_works, |unit, is_new| {
        if all && !is_new {
            return Ok(true);
        }
        let ties_code = (now_works.stage_of(&unit.stage)).is_some_and(|stage| {
            let states = &stage.layer.facts().rows.states;
            ties.iter().any(|role| states.contains(role))
        });
        if !ties_code {
            return Ok(false);
        }
        let Some(reread) =
            (now_works.rereads(unit, now, (&was_works, was))).filter(|reread| !reread.is_empty())
        else {
            return Ok(false);
        };
        for node in reread {
            let is_answered = if is_new {
                answered.compared().settles(node)
            } else {
                answered.node(node).map_err(crate::trees::unreadable)?
            };
            if !is_answered {
                return Ok(false);
            }
        }
        Ok(true)
    })
}

/// Whether `path` is a file of the design's text.
fn is_design_text(path: &RepoPath) -> bool {
    DesignFile::in_repo(path).is_some_and(|file| file.as_text().is_some())
}

/// Whether an edit has derived writes or changed a path that a unit watches.
fn triggers_writes(
    engine: &Engine,
    at: &Revision<'_>,
    works: &Works,
    changed: &[RepoPath],
) -> bool {
    let derived = engine.layers().in_use().derives_touch(changed)
        && matches!(at.derive(), Ok(writes) if !writes.is_empty());
    derived
        || works.iter().any(|(_, work)| {
            work.units().values().any(|unit| {
                unit.stated()
                    .watched()
                    .iter()
                    .any(|path| changed.contains(path))
            })
        })
}

/// The keys of the rows of `ties` whose `lost-row` row, by its kind in `row_kinds`, `open` holds.
pub(crate) fn lost_ties(
    open: &Rows,
    ties: &fair_ties::TiesAt,
    row_kinds: &crate::RowKinds,
) -> BTreeSet<fair_base::RowKey> {
    (open.iter())
        .filter(|row| row_kinds.kind_of(row) == Some(&kinds::LOST_ROW))
        .filter_map(|row| row.at().node())
        .flat_map(|node| ties.of_node(node))
        .map(|resolved| resolved.tie())
        .filter(|tie| open.get(&lost_row(tie).id()).is_some())
        .map(Tie::row_key)
        .collect()
}

/// A row for each finding of the head's design check that `open` holds no row of, leaving out the `ties.gone` finding of each tie in `lost`, which already opens a `lost-row` row.
pub(crate) fn new_findings(
    design: &DesignRun,
    lost: &BTreeSet<fair_base::RowKey>,
    open: &Rows,
) -> Vec<Row> {
    let gone = fair_ties::codes::TiesCode::Gone.declared();
    let mut opened = Vec::new();
    for finding in design.findings().unwrap_or_default() {
        if lost
            .iter()
            .any(|row| finding.key().is_stated_row(gone, row))
        {
            continue;
        }
        let Some(row) = Row::found(finding) else {
            continue;
        };
        if open.get(&row.id()).is_none() {
            opened.push(row);
        }
    }
    opened
}

/// Whether the design changed between `before` and `after`, comparing newly added unnamed nodes by keyed whole where possible.
fn design_changed(before: &fair_lang::Design, after: &fair_lang::Design) -> bool {
    let keyed = after.keyed_whole(Some(before)).ok().flatten();
    let presence = keyed.as_ref().unwrap_or(after).changes(before);
    presence
        .iter()
        .any(|item| item.changed_presence().is_some())
}

impl Carrying {
    /// Takes what following found, read over taken readings not yet followed: the changes to try in order as the asks the edit owes, the rows it opens and the hand edits it keeps waiting for one rows commit, and the head it followed to as the tip.
    pub(crate) fn followed(&mut self, follow: Follow) {
        // A forward carry plans the stale sections anyway, so a move of the findings owes no run of its own.
        self.found_read(follow.found, !follow.asks.carries());
        let state = &mut self.state;
        let edit = state.edit.edit(&mut state.clock);
        if let Editing::Taken(taken) = &mut edit.editing {
            taken.followed = Some(follow.head.clone());
            taken.moves = follow.moves;
            taken.renamed = follow.renamed;
        }
        state.edit_owed().followed(&follow.asks);
        // A span a land was built over leaves the tip at the land.
        if state.work.under.is_some() {
            state.work.edit(&mut state.clock).under = None;
        } else {
            state.tip.set(Some(follow.head), &mut state.clock);
        }
        if !follow.opened.is_empty()
            || !follow.took.is_empty()
            || !follow.kept.is_empty()
            || !follow.same.is_empty()
            || !follow.agreed.is_empty()
        {
            let waiting = state.waiting.edit(&mut state.clock);
            for (node, fold) in follow.agreed {
                waiting.agree(node, fold);
            }
            waiting.add(follow.opened);
            waiting.take(follow.took);
            waiting.says_same(follow.same);
            for (path, blob) in follow.kept {
                waiting.keep(path, blob);
            }
        }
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
    let laid = repository.laid(tip)?;
    let reached = repository.laid_reaches(&laid, commit)?;
    if !reached {
        return Ok(None);
    }
    let mut span: BTreeSet<RepoPath> = repository.paths_of(commit)?.into_iter().collect();
    let mut carried_by = Vec::new();
    let marks = repository.marks()?;
    for (key, at) in &marks.landed {
        let Some(change) = key.id::<crate::ChangeId>() else {
            continue;
        };
        let message = repository.message(&repository.laid(at)?.code)?;
        let names = (message.cause::<crate::LandReason>())
            .is_some_and(|cause| cause.names(fair_project::Lined::id(commit)));
        if !names {
            continue;
        }
        if let Some(onto) = repository.landed_onto(key)? {
            span.extend(
                repository
                    .at(at)?
                    .since(&repository.at(&onto)?)?
                    .into_keys(),
            );
        }
        carried_by.push(change);
    }
    carried_by.sort_by_key(|change| std::cmp::Reverse(*change));
    Ok(Some(LandedEdit {
        span: span.into_iter().collect(),
        carried_by,
    }))
}

/// Only a unit already carried can claim a new file under its outputs.
fn addition_carries_back(
    at: &Revision<'_>,
    record: &CarryRecord,
    writers: &[(&Stage, &UnitKey)],
    path: &RepoPath,
) -> Result<bool, CarryError> {
    for (stage, unit) in writers {
        if stage.layer.carries_back()
            && record
                .part(&LayerUnit::of(stage, (*unit).clone()))
                .is_some()
            && let Some(view) = at.stage(stage)
            && view
                .addition_carries_back(unit, path)
                .map_err(|e| CarryError(Carried::Layer(stage.layer.name().clone(), e)))?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether each layer of one of `writers` that carries an edit of its outputs back says that `edit` reaches no unit of it.
fn asks_nothing(
    at: &Revision<'_>,
    writers: &[(&Stage, &UnitKey)],
    edit: &HandEdit<'_>,
) -> Result<bool, CarryError> {
    let stages: BTreeSet<&Stage> = writers.iter().map(|(stage, _)| *stage).collect();
    for stage in stages {
        if !stage.layer.carries_back() {
            continue;
        }
        let reached = match at.stage(stage) {
            Some(stage_at) => (stage_at.units_of_edit(edit))
                .map_err(|e| CarryError(Carried::Layer(stage.layer.name().clone(), e)))?,
            None => None,
        };
        if reached.is_none_or(|units| !units.is_empty()) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Whether a layer of one of `writers`, the units of `works` that write an edited output, carries the edit back: a layer with back steps, and for a removal, `kept` false, one whose word on the unit's outputs over `at` says the removal carries back, as the files there say which of the unit's other outputs stay.
fn writers_carry_back(
    at: &Revision<'_>,
    works: &Works,
    writers: &[(&Stage, &UnitKey)],
    kept: bool,
) -> Result<bool, CarryError> {
    for (stage, unit) in writers {
        if !stage.layer.carries_back() {
            continue;
        }
        if kept {
            return Ok(true);
        }
        let unit_at = LayerUnit::of(stage, (*unit).clone());
        let (Some(stage_at), Some(stated)) = (at.stage(stage), works.unit(&unit_at)) else {
            continue;
        };
        let mut stays = BTreeSet::new();
        for path in (stated.stated().outputs().iter()).filter_map(fair_base::RepoEntry::as_file) {
            if (at.at().files().is_file(path)).map_err(crate::trees::unreadable)? {
                stays.insert(path.clone());
            }
        }
        let left = |path: &RepoPath| stays.contains(path);
        let carries = (stage_at.removal_carries_back(unit, &left))
            .map_err(|e| CarryError(Carried::Layer(stage.layer.name().clone(), e)))?;
        if carries {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The digest of `tie`'s line, which keys a row about it.
pub(crate) fn tie_digest(tie: &Tie) -> fair_base::Digest {
    fair_base::Digest::of_saved(&fair_base::SavedText::of(tie))
}

/// The row the follow opens of `tie`, a row whose code the edit's commits moved with nothing to say for certain where.
fn lost_row(tie: &Tie) -> Row {
    let at = tie.node().map_or(RowAt::Nothing, RowAt::Node);
    let text = format!(
        "The edit's commits moved the code this row of the ties table names, and nothing says for certain where: {}",
        fair_base::Word::word(tie)
    );
    let found = fair_base::FindingKind::from(fair_base::ReportKind::CONCRETE_EDIT_NEEDED);
    let noted = (Noted::new(&kinds::LOST_ROW, at, found, fair_base::said!(&text)))
        .detailed(&tie_digest(tie))
        .suggesting(fair_base::CitedText::from(
            "Point the row at the code, or remove it.",
        ));
    fair_propagate::row_of_noted(&noted)
}

/// The row of a hand edit no layer carries back.
fn hand_edit_row(path: &RepoPath, upstream: bool, from: &ViewCommit) -> Row {
    let by = if upstream { "upstream" } else { "by hand" };
    let text = format!(
        "{path} was edited {by} after {from}, and no layer carries that back to the design. The edit stays until a carry writes this output."
    );
    let found = fair_base::FindingKind::from(fair_base::ReportKind::CONCRETE_EDIT_NEEDED);
    let at = RowAt::Path(path.clone());
    let noted = (Noted::new(&kinds::HAND_EDIT, at, found, fair_base::said!(&text)))
        .suggesting(fair_base::CitedText::from(HAND_EDIT_SUGGESTED));
    fair_propagate::row_of_noted(&noted)
}

/// What a hand edit's row suggests.
const HAND_EDIT_SUGGESTED: &str = "Say the same in the design, or revert the commit.";

/// The row of `node`, or of the rows of no node for none, whose rows of the ties table a person edited and no unit of their judge carries back.
fn unjudged_row(node: Option<fair_base::NodeKey>, from: &ViewCommit) -> Row {
    let (at, rows) = match node {
        Some(node) => (
            RowAt::Node(node),
            format!("The rows of {}", RowAt::Node(node)),
        ),
        None => (RowAt::Nothing, "Rows of no node".to_owned()),
    };
    let text = format!(
        "{rows} in the ties table were edited by hand after {from}, and no layer carries that back to the design. The rows stand as edited, and carry on to what reads them."
    );
    let found = fair_base::FindingKind::from(fair_base::ReportKind::CONCRETE_EDIT_NEEDED);
    let noted = (Noted::new(&kinds::HAND_EDIT, at, found, fair_base::said!(&text)))
        .suggesting(fair_base::CitedText::from(HAND_EDIT_SUGGESTED));
    fair_propagate::row_of_noted(&noted)
}
