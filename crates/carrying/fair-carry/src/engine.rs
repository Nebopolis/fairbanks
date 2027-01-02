use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use fair_base::{
    BlobId, NamedPath, NodeKey, ObjectId, Outlined, PartKey, RepoEntry, RepoPath, TreeId,
};
use fair_lang::{Design, FindingWords, KindName, Kinds, LayerName};
use fair_layer::engine::{LayerInUse, Revision};
use fair_layer::{DesignWork, Found, Index, Runs, Written};
use fair_os::Runner;
use fair_project::{Folder, ProjectAt, ReadCommit, Report, Repository, Snapshot, ViewCommit};
use fair_propagate::{CarryRecord, LayerUnit, Layers, RowUse, Works};
use serde::{Deserialize, Serialize};

use crate::error::Carried;
use crate::reading::UnreadSpan;
use crate::state::State;
use crate::{
    CarryError, ChangeId, Departing, Model, ReportRefused, Rerun, ReviewTaken, Row, RowId,
    RowKinds, RowNote, Rows, Target,
};
use fair_run::{CheckResult, Checks, DesignCheck, DesignRun, SlotOutput};

/// Where a job with no tip on record stands in git, as [`Engine::standing`] reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FreshStart {
    tip: ViewCommit,
    last: Option<ChangeId>,
}

impl FreshStart {
    /// The state starts here: its tip, and the point its work counts changes from, are the tip, and its next change takes an id past the greatest on record.
    pub(crate) fn sets(self, state: &mut State) {
        state.tip.set(Some(self.tip.clone()), &mut state.clock);
        state.work.edit(&mut state.clock).since = Some(self.tip);
        if let Some(last) = self.last {
            state.job.edit(&mut state.clock).resumed_after(last);
        }
    }
}

/// Where the tip's code index comes from.
#[derive(Clone, Debug, Default)]
pub enum IndexSource {
    /// Each target's indexer, run in a slot of the check pool.
    #[default]
    Indexers,
    /// An empty index, or the failure it reads as, as a test gives it.
    Given(GivenIndex),
}

/// An empty index in place of a run, or the failure a test sets, with how many it gave.
#[derive(Clone, Debug, Default)]
pub struct GivenIndex(Arc<Mutex<IndexGiven>>);

/// What a given index fails with, and how many it gave.
#[derive(Debug, Default)]
struct IndexGiven {
    failure: Option<fair_base::CrateWords>,
    made: u64,
}

impl GivenIndex {
    /// Makes each later index fail, saying `why`, by its giver.
    pub fn fail(&self, why: fair_base::CrateWords) {
        self.given().failure = Some(why);
    }

    /// How many indexes it gave.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn made(&self) -> u64 {
        self.given().made
    }

    fn given(&self) -> std::sync::MutexGuard<'_, IndexGiven> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The failure set, if any, or else one more index given.
    fn failure(&self) -> Option<fair_base::CrateWords> {
        let mut given = self.given();
        if given.failure.is_none() {
            given.made = given.made.saturating_add(1);
        }
        given.failure.clone()
    }
}

/// The code index each kind in use with an indexer made of the code one tip holds, each kept as a blob, and keyed by the tree of that code, so a tip whose code is the same needs no index again. [`Engine::index`] makes one, and the saved state holds the one it keeps.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct IndexMade {
    pub(crate) code: TreeId,
    pub(crate) tip: ViewCommit,
    pub(crate) blobs: BTreeMap<KindName, BlobId>,
    /// Each kind's index read from its blob and decoded once, the first time a read asks, shared by every copy of the state and not saved.
    #[serde(skip)]
    pub(crate) read: IndexRead,
}

impl IndexMade {
    /// An empty index record for `code` at `tip`, kept after an indexer fails so the same code tree is not re-indexed or reported again.
    pub(crate) fn empty(code: TreeId, tip: ViewCommit) -> IndexMade {
        IndexMade {
            code,
            tip,
            blobs: BTreeMap::new(),
            read: IndexRead::default(),
        }
    }

    /// Each kind's index, read from its blob and decoded the first time.
    pub(crate) fn indexes(
        &self,
        repository: &Repository,
    ) -> Result<&BTreeMap<KindName, Index>, CarryError> {
        crate::change::read_once(&self.read.0, || {
            let mut read = BTreeMap::new();
            for (kind, blob) in &self.blobs {
                let index = repository
                    .read::<Index>(blob)?
                    .present()
                    .map_err(|error| CarryError(Carried::Unindexed(kind.clone(), error)))?
                    .ok_or_else(|| CarryError(Carried::NoIndex(kind.clone())))?;
                read.insert(kind.clone(), index);
            }
            Ok(read)
        })
    }
}

/// Each kind's index of an [`IndexMade`], decoded once and shared by every copy of the state.
#[derive(Clone, Default)]
pub(crate) struct IndexRead(Arc<OnceLock<BTreeMap<KindName, Index>>>);

impl std::fmt::Debug for IndexRead {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("IndexRead")
    }
}

/// Every read of one index's blobs is alike.
impl PartialEq for IndexRead {
    fn eq(&self, _: &IndexRead) -> bool {
        true
    }
}

impl Eq for IndexRead {}

/// The tip and the index blobs.
impl fair_base::Parts<ObjectId> for IndexMade {
    fn parts(&self, each: &mut dyn FnMut(ObjectId)) {
        each(self.tip.id().object());
        for blob in self.blobs.values() {
            each(blob.object());
        }
    }
}

/// The kinds of deliverable the engine carries, those of the targets it is given, with their layers in order, and the kinds of rows the host raises; a copy shares them.
#[derive(Clone)]
pub struct Engine {
    layers: Layers,
    index: IndexSource,
    /// On a limited host, the last design check it ran over every deliverable, by its tree.
    whole_check: Arc<Mutex<Option<(TreeId, DesignRun)>>>,
    #[cfg(test)]
    works_before_reads: Arc<std::sync::atomic::AtomicUsize>,
    #[cfg(test)]
    whole_checks: Arc<std::sync::atomic::AtomicUsize>,
}

/// What a design check left for the pages that show findings: the findings, and the layers that show them.
#[derive(Clone, Debug)]
pub(crate) struct Seen {
    /// The findings some page shows.
    pub(crate) found: Found,
    /// The layers of the kinds whose deliverables hold check codes, which a move of the findings owes a run of.
    pub(crate) layers: Vec<LayerName>,
}

/// Whether `layer` is planned from the design and the record.
fn planned(layer: &LayerInUse) -> bool {
    layer.runs() == Runs::Planned
}

impl Engine {
    /// The engine of the kinds `targets` declare.
    ///
    /// # Errors
    /// The kinds do not read or share a name, a layer's name or a code, two row kinds take one head, two layers take holds that name none, two layers of one kind judge one role, a layer sets `runs_docs` without `runs_checks` or while deferring doc lints, two layers apply one kind of row, or a kind keeps its state where another does.
    pub fn new(targets: &[Box<dyn Target>]) -> Result<Engine, CarryError> {
        Ok(Engine {
            layers: Layers::new(targets, &[])?,
            index: IndexSource::default(),
            whole_check: Arc::default(),
            #[cfg(test)]
            works_before_reads: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            #[cfg(test)]
            whole_checks: Arc::default(),
        })
    }

    /// How many times [`Engine::works_before`] read the edit-start works since this engine was created.
    #[cfg(test)]
    pub(crate) fn works_before_reads(&self) -> usize {
        self.works_before_reads
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// How many design checks over every deliverable a limited host ran since this engine was created.
    #[cfg(test)]
    pub(crate) fn whole_checks(&self) -> usize {
        self.whole_checks.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// The engine with the tip's code index made as `source` says, in place of each target's indexer.
    #[must_use]
    pub fn indexed_by(self, source: IndexSource) -> Engine {
        Engine {
            index: source,
            ..self
        }
    }

    /// The engine for a project whose checks this machine gives the environment `env`, which its layers read as `fair_layer::Over::check_env`.
    #[must_use]
    pub fn with_check_env(self, env: &[(String, String)]) -> Engine {
        Engine {
            layers: self.layers.with_check_env(env),
            ..self
        }
    }

    /// The engine for a project whose checks `runner` runs, which its layers read as `fair_layer::Over::check_runner`.
    #[must_use]
    pub fn with_check_runner(self, runner: Arc<dyn Runner>) -> Engine {
        Engine {
            layers: self.layers.with_check_runner(runner),
            ..self
        }
    }

    /// The engine for a host that works on the deliverables `active` names, all where none.
    #[must_use]
    pub fn with_active(self, active: Option<&crate::Active>) -> Engine {
        Engine {
            layers: self.layers.with_active(active),
            ..self
        }
    }

    /// The deliverables it works on, all where none.
    #[must_use]
    pub fn active(&self) -> Option<&crate::Active> {
        self.layers.in_use().active()
    }

    /// The engine of a host that leaves nothing out, which answers what holds of the whole design.
    #[must_use]
    pub(crate) fn whole(&self) -> Engine {
        self.clone().with_active(None)
    }

    /// Whether it works on the deliverable `key` of `design`.
    pub(crate) fn works_on(&self, design: &Design, key: NodeKey) -> bool {
        self.layers.in_use().works_on(design, key)
    }

    /// The design check of `tree` over every deliverable, which a limited host runs once for a tree.
    ///
    /// # Errors
    /// The check gave no verdict.
    fn whole_check(&self, tree: &Snapshot<'_>) -> Result<DesignRun, CarryError> {
        let mut last = (self.whole_check.lock()).unwrap_or_else(PoisonError::into_inner);
        if let Some((of, run)) = last.as_ref()
            && of == tree.tree()
        {
            return Ok(run.clone());
        }
        #[cfg(test)]
        self.whole_checks
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let run = self.whole().design_check().check(tree.at()?)?;
        *last = Some((tree.tree().clone(), run.clone()));
        Ok(run)
    }

    /// The works of the whole engine over `tree`, on a limited host; none on a full one, whose own works are whole.
    ///
    /// # Errors
    /// A layer, the design or the tree does not read.
    pub(crate) fn whole_works(
        &self,
        tree: &Snapshot<'_>,
        found: &Found,
    ) -> Result<Option<Works>, CarryError> {
        if self.active().is_none() {
            return Ok(None);
        }
        let whole = self.whole();
        Ok(Some(Engine::works(&whole.read(tree.at()?, found))?))
    }

    /// The layers in use.
    pub(crate) fn layers(&self) -> &Layers {
        &self.layers
    }

    /// The whole design check over the kinds in use, which a job's checks run and the design check of a folder runs.
    #[must_use]
    pub fn design_check(&self) -> DesignCheck {
        DesignCheck::over(Arc::clone(self.layers.in_use()))
    }

    /// The outlines the layers in use keep, which the design tool's doc view reads.
    #[must_use]
    pub fn outlines(&self) -> &dyn fair_project::Outlines {
        self
    }

    /// The project `at`, read with its stages and the findings `found` the pages show: the one way the engine reaches a layer over a revision.
    pub(crate) fn read<'a>(&'a self, at: ProjectAt<'a>, found: &'a Found) -> Revision<'a> {
        self.layers.in_use().read_found(at, found)
    }

    /// The findings that the deliverables of `design` show, of the design check `run` makes, or on a limited host of a whole one over `tree`, with the layers that show them: none at all, without calling either, where no deliverable holds a check code; `None` where the check gave no verdict, which leaves a snapshot as it was.
    pub(crate) fn found_of(
        &self,
        design: &Design,
        tree: &Snapshot<'_>,
        run: impl FnOnce() -> Option<DesignRun>,
    ) -> Option<Seen> {
        let layers = self.layers.in_use().layers_showing(design);
        if layers.is_empty() {
            return Some(Seen {
                found: Found::default(),
                layers,
            });
        }
        // A page shows what the whole design's check finds, which `run` of a limited host is not.
        let run = match self.active() {
            None => run()?,
            Some(_) => self.whole_check(tree).ok()?,
        };
        let found = Found::of(design, run.findings().ok()?);
        Some(Seen { found, layers })
    }

    /// The outlines `parts` name of the folder, read with the findings of a design check the engine runs only where a page that shows findings has a section that states one of `parts`.
    fn outlined(
        &self,
        folder: &Folder,
        parts: &BTreeSet<PartKey>,
    ) -> Result<Vec<Outlined>, CarryError> {
        let at = folder.at()?;
        let found = if Found::asked_of(at.design(), parts) {
            // A check with no verdict leaves the page without findings.
            let run = self.whole().design_check().check(folder.at()?).ok();
            let findings = run.as_ref().and_then(|run| run.findings().ok());
            findings.map(|findings| Found::of(at.design(), findings))
        } else {
            None
        };
        let found = found.unwrap_or_default();
        let revision = self.layers.in_use().read_found(at, &found);
        let mut out = Vec::new();
        for stage in revision.stages() {
            let failed = |e| CarryError(Carried::Layer(stage.stage().layer.name().clone(), e));
            out.extend(stage.outline(parts).map_err(failed)?);
        }
        Ok(out)
    }

    /// Each layer of the kinds in use that runs as a pass, in order.
    pub(crate) fn passes(&self) -> impl Iterator<Item = &LayerInUse> {
        (self.layers.in_use().layers()).filter(|layer| layer.runs() == Runs::Pass)
    }

    /// Whether `name` is a layer in use that runs as a pass.
    #[must_use]
    pub fn is_pass_layer(&self, name: &LayerName) -> bool {
        self.passes().any(|layer| layer.name() == name)
    }

    /// The work on the design that the layer `name` does, where it does any.
    #[must_use]
    pub fn design_work(&self, name: &LayerName) -> Option<DesignWork> {
        (self.passes().find(|layer| layer.name() == name))
            .and_then(|layer| layer.facts().design_work)
    }

    /// Each layer in use that does `work` on the design.
    pub(crate) fn designing(&self, work: DesignWork) -> impl Iterator<Item = &LayerInUse> {
        (self.passes()).filter(move |layer| layer.facts().design_work == Some(work))
    }

    /// Each planned layer's work over each deliverable of its kind at `revision`.
    pub(crate) fn works(revision: &Revision<'_>) -> Result<Works, CarryError> {
        Ok(Works::of(revision, &planned)?)
    }

    /// The works over `from`, the commit an edit began from, of each planned layer in `only`: called once per missing routed layer set by [`crate::reading::Editing::works_before`] and cached for the edit.
    pub(crate) fn works_before(
        &self,
        repository: &Repository,
        from: &ViewCommit,
        only: &BTreeSet<LayerName>,
        found: &Found,
    ) -> Result<Works, CarryError> {
        #[cfg(test)]
        self.works_before_reads
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let routes = |layer: &LayerInUse| planned(layer) && only.contains(layer.name());
        let tree = repository.at(from)?;
        let revision = self.read(tree.at()?, found);
        Ok(Works::of(&revision, &routes)?)
    }

    /// Each planned layer whose units read or which judges a role of `roles`.
    pub(crate) fn routed_layers(
        &self,
        roles: &BTreeSet<fair_ties::TieRole>,
    ) -> BTreeSet<LayerName> {
        self.layers
            .in_use()
            .layers()
            .filter(|layer| {
                let held = &layer.facts().rows;
                planned(layer)
                    && (roles.iter()).any(|role| {
                        RowUse::Reads.takes(held, *role) || RowUse::Judges.takes(held, *role)
                    })
            })
            .map(|layer| layer.name().clone())
            .collect()
    }

    /// The kinds as the language loads over them, with their layers' names and finding codes, which a repository reads designs over.
    #[must_use]
    pub fn kinds(&self) -> &Kinds {
        self.layers.kinds()
    }

    /// The kinds of rows in use, which the rows file is read against.
    #[must_use]
    pub fn row_kinds(&self) -> RowKinds {
        self.layers.row_kinds()
    }

    /// The layers a run may name, in order.
    #[must_use]
    pub fn runnable(&self) -> Vec<LayerName> {
        (self.layers.in_use().layers())
            .map(|layer| layer.facts().name.clone())
            .collect()
    }

    /// What a revision owes: the record, each layer's work, what is stale and what an import would adopt.
    ///
    /// # Errors
    /// A layer or the record fails.
    pub(crate) fn look(&self, snapshot: &Snapshot<'_>, found: &Found) -> Result<Look, CarryError> {
        Ok(self.look_departing(snapshot, &[], found)?.0)
    }

    /// The look at `snapshot`, and the outputs `changed` touched that depart from what the design's copy states there, read over one revision.
    pub(crate) fn look_departing(
        &self,
        snapshot: &Snapshot<'_>,
        changed: &[RepoPath],
        found: &Found,
    ) -> Result<(Look, Vec<Departing>), CarryError> {
        let record = CarryRecord::at(snapshot, &self.layers)?;
        let revision = self.read(snapshot.at()?, found);
        let works = Self::works(&revision)?;
        let waits = record.unchanged(&Rows::at(snapshot)?.rows, &revision)?;
        let unrealized = works.unrealized(&revision, &waits)?;
        let adopted = works.adopted(&record, snapshot, &unrealized)?;
        let departing = if changed.is_empty() {
            Vec::new()
        } else {
            departing_over(&revision, &works, changed)?
        };
        let owed = works.owed(&record, &unrealized);
        let look = Look {
            stale: works.outputs_of(&owed),
            adopted: works.outputs_of(&adopted),
            works,
            owed,
        };
        Ok((look, departing))
    }

    /// The outputs the carry record at `snapshot` holds, each with the blob it was carried as, which a dry run compares a revision's files with.
    ///
    /// # Errors
    /// The record does not read.
    pub fn carried(
        &self,
        snapshot: &Snapshot<'_>,
    ) -> Result<BTreeMap<RepoPath, BlobId>, CarryError> {
        let record = CarryRecord::at(snapshot, &self.layers)?;
        Ok((record.outputs().iter())
            .map(|(path, carried)| (path.clone(), carried.blob().clone()))
            .collect())
    }

    /// The model the reader of an edit runs on, as the settings at `commit` name it.
    pub(crate) fn reader_model(
        repository: &Repository,
        commit: &ViewCommit,
    ) -> Result<Model, CarryError> {
        let tree = repository.at(commit)?;
        let named = tree.settings()?.reader_model.as_ref();
        Ok(Model::of(named, Some(crate::reading::Reader::TIER)))
    }

    /// The rows of the kinds that recheck and that `open` holds, as they hold of `commit`, whose own tree `design` checked, with `record` what is carried there: the design check's findings there, those each layer notes, a dropped cascade's while an output stays stale, and those of a left-out edit that still waits; a write of the rows closes the open ones these lack. Where the commit's design did not read, which states nothing of it, the open rows stand as they are.
    pub(crate) fn recheck(
        &self,
        repository: &Repository,
        (commit, design): (&ViewCommit, &DesignRun),
        record: &CarryRecord,
        open: &Rows,
        found: &Found,
    ) -> Result<Rows, CarryError> {
        let own = self.rechecked(repository, (commit, design), record, open, found)?;
        let kinds = self.row_kinds();
        let unfound: Vec<Row> = (open.iter())
            .filter(|row| kinds.kind_of(row).is_some_and(|kind| kind.rechecked))
            .filter(|row| own.get(&row.id()).is_none())
            .cloned()
            .collect();
        if self.active().is_none() || unfound.is_empty() {
            return Ok(own);
        }
        // What a limited host leaves out keeps its rows, so its recheck closes only what a full host would.
        let whole = self.whole();
        let all = (self.whole_check(&repository.at(commit)?))
            .and_then(|design| whole.rechecked(repository, (commit, &design), record, open, found));
        // A layer it leaves out that fails says nothing of the rows, which then stand.
        let stand: Vec<Row> = match all {
            Ok(all) => (unfound.iter())
                .filter_map(|row| all.get(&row.id()).cloned())
                .collect(),
            Err(_) => unfound,
        };
        Ok(Rows::from(
            own.iter().cloned().chain(stand).collect::<Vec<_>>(),
        ))
    }

    /// The rows that [`Engine::recheck`] finds of the deliverables it works on.
    fn rechecked(
        &self,
        repository: &Repository,
        (commit, design): (&ViewCommit, &DesignRun),
        record: &CarryRecord,
        open: &Rows,
        found: &Found,
    ) -> Result<Rows, CarryError> {
        let Ok(findings) = design.findings() else {
            return Ok(open.clone());
        };
        let snapshot = repository.at(commit)?;
        let revision = self.read(snapshot.at()?, found);
        let mut rows: Vec<Row> = findings.iter().filter_map(Row::found).collect();
        for stage_at in revision.stages() {
            let failed = |e| CarryError(Carried::Layer(stage_at.stage().layer.name().clone(), e));
            rows.extend(
                stage_at
                    .noted()
                    .map_err(failed)?
                    .iter()
                    .map(fair_propagate::row_of_noted),
            );
        }
        let works = Self::works(&revision)?;
        let waits = record.unchanged(open, &revision)?;
        let owed = works.owed(record, &works.unrealized(&revision, &waits)?);
        let stale: BTreeSet<RepoPath> = (works.outputs_of(&owed).into_iter())
            .filter_map(|output| output.as_file().cloned())
            .collect();
        let kinds = self.row_kinds();
        for row in open.iter() {
            if crate::left_out::waits(row, &snapshot, record, &works)? {
                rows.push(row.clone());
            }
            let dropped = kinds.kind_of(row) == Some(&fair_propagate::kinds::CASCADE_DROPPED);
            if dropped && row.at().path().is_some_and(|path| stale.contains(path)) {
                rows.push(row.clone());
            }
        }
        Ok(Rows::from(rows))
    }

    /// The run that applies the suggested edit of `row`: the layer whose facts say it applies the row's kind, over the row's place, with the suggestion as its note; none when no layer in use applies the kind or the row suggests nothing.
    #[must_use]
    pub fn applying(&self, row: &Row) -> Option<Rerun> {
        if row.suggested().text().is_empty() {
            return None;
        }
        let kind = self.row_kinds().kind_of(row)?;
        let layer =
            (self.layers.in_use().layers()).find(|layer| layer.facts().applies.contains(&kind))?;
        Some(Rerun {
            layers: vec![layer.facts().name.clone()],
            paths: (row.at().path().cloned().map(NamedPath::from))
                .into_iter()
                .collect(),
            note: Some(crate::RunNote::Suggested(row.clone())),
            applies: Some(row.id()),
            ..Rerun::default()
        })
    }

    /// A reviewer's close of an open row `key` with `reason`, checked against `open`; refused when a reviewer may not close that row.
    ///
    /// # Errors
    /// The row is not open or its kind is not one a reviewer closes.
    pub fn reviewed_close(
        &self,
        open: &Rows,
        key: RowId,
        reason: fair_project::NonBlankWords,
    ) -> Result<(RowId, fair_base::SentWords), ReportRefused> {
        if !open.reviewer_closes(&key, &self.row_kinds()) {
            return Err(ReportRefused(crate::task::ReportRefusedKind::Unclosable(
                key,
            )));
        }
        Ok((key, reason.into()))
    }

    /// A reviewer's report read over `tree`: an open, its place named against the design and files by the one rule a task's report is named by, with what `tree` holds there, or a close of a row `open` holds whose kind a reviewer closes; a refusal goes back to the reviewer.
    ///
    /// # Errors
    /// The files at `tree` do not read.
    pub fn reviewed(
        &self,
        tree: &fair_project::Snapshot<'_>,
        open: &Rows,
        report: Report<RowId>,
    ) -> Result<Result<ReviewTaken, ReportRefused>, CarryError> {
        let at = &tree.at()?;
        Ok(match report {
            Report::Diagnostic { .. } => {
                Err(ReportRefused(crate::task::ReportRefusedKind::StaleEvidence))
            }
            Report::Close { key, reason } => self
                .reviewed_close(open, key, reason)
                .map(|(key, reason)| ReviewTaken::closes(key, reason)),
            Report::Open {
                at: place,
                targets,
                kind,
                text,
                suggested,
            } => {
                let place = match crate::task::name_place(at, place.place(), kind, &targets)? {
                    Ok(place) => place,
                    Err(refused) => return Ok(Err(refused)),
                };
                let reported = &fair_propagate::kinds::REPORTED;
                let mut detail = fair_base::SavedText::new();
                detail.fixed("review-").add(&kind);
                let text = fair_base::SentWords::from(text);
                let noted = (fair_layer::Noted::new(reported, place, kind.into(), text.into()))
                    .detailed(&detail)
                    .suggesting(fair_base::CitedText::from(&fair_base::WordsOf::<
                        fair_lang::FindingCites,
                        fair_base::Sent,
                    >::from(
                        suggested
                    )));
                let row = fair_propagate::row_of_noted(&noted)
                    .spoken_at(tree)?
                    .targeting(targets);
                Ok(ReviewTaken::opens(RowNote(row)))
            }
        })
    }

    /// The commits past the view `tip` up to `head` the job did not land, as the repository reads them, with whether git still has the tip and whether they change any file.
    pub(crate) fn span(
        &self,
        repository: &Repository,
        tip: &ViewCommit,
        head: &ViewCommit,
    ) -> Result<UnreadSpan, CarryError> {
        let gone = !repository.holds(tip);
        let to = repository.at(head)?;
        let past = self.unread(repository, tip, head)?;
        let cancels = !gone && repository.at(tip)?.tree() == to.tree();
        Ok(UnreadSpan {
            from: tip.clone(),
            to: head.clone(),
            past,
            gone,
            cancels,
        })
    }

    /// Commits a worker's standing worktree `tree` over `input`, so a relaunched or stuck task keeps its edits.
    ///
    /// # Errors
    /// Git does not write the commit.
    pub fn keep_edits(
        &self,
        repository: &Repository,
        tree: &fair_project::Snapshot<'_>,
        input: &ReadCommit,
    ) -> Result<ReadCommit, CarryError> {
        let message = fair_project::NewMessage::new("Keep a worker's edits");
        Ok(repository.commit_of(tree, &[input], &message)?)
    }

    /// Where a job with no tip on record stands in git, with `first` the layout's first tip when it gives one, else [`Engine::first_tip`] at HEAD: the newest landed point of the job's line from there, past the host's own commits, or the commit before an older edit that a limited host left to this one, and the greatest change id the journal holds.
    ///
    /// # Errors
    /// Git or the record fails.
    pub fn standing(
        &self,
        repository: &Repository,
        first: Option<ViewCommit>,
    ) -> Result<FreshStart, CarryError> {
        let first = match first {
            Some(first) => first,
            None => self.first_tip(repository, &repository.head()?)?,
        };
        let tip = repository.landed_point(&first)?;
        Ok(FreshStart {
            tip: self.before_left_out(repository, tip)?,
            last: repository.last_change()?,
        })
    }

    /// A native job's first tip, which the repository's start takes from its caller: `head` when no carry record stands at `head`, else the commit that last changed the carry record on the line of `head`, stepped back while the outputs it carried lag the record, those of a deliverable it leaves out apart.
    ///
    /// # Errors
    /// Git or the record fails.
    pub fn first_tip(
        &self,
        repository: &Repository,
        head: &ViewCommit,
    ) -> Result<ViewCommit, CarryError> {
        if repository.at(head)?.blob(&CarryRecord::path())?.is_none() {
            return Ok(head.clone());
        }
        let code = repository.laid(head)?.code;
        let changed = repository.path_commits(&code, &CarryRecord::path(), 1)?;
        let Some(mut at) = changed.into_iter().next() else {
            return Ok(head.clone());
        };
        let limited_to = match self.active() {
            Some(_) => (self.layers.in_use()).limited_to(repository.at(head)?.design()?),
            None => None,
        };
        let works_on = |stage: &fair_layer::engine::Stage| {
            (limited_to.as_ref()).is_none_or(|keys| keys.contains(&stage.deliverable))
        };
        let mut last: Option<ViewCommit> = None;
        loop {
            let read = repository.read_of(&at)?;
            let tree = repository.at(&read)?;
            let record = match CarryRecord::at(&tree, &self.layers) {
                Ok(record) => record,
                Err(why) => match last {
                    Some(prev) => return Ok(prev),
                    None => return Err(why.into()),
                },
            };
            let Some(parent) = repository.parent(&at)? else {
                return Ok(read);
            };
            let parent_read = repository.read_of(&parent)?;
            let parent_tree = repository.at(&parent_read)?;
            let mut lags = false;
            for (path, carried) in record.outputs() {
                let blob = tree.blob(path)?;
                if blob.as_ref() != Some(carried.blob())
                    && carried.by().is_none_or(works_on)
                    && blob != parent_tree.blob(path)?
                {
                    lags = true;
                    break;
                }
            }
            if lags {
                last = Some(read);
                at = parent;
            } else {
                return Ok(read);
            }
        }
    }

    /// Each target's code index of `tip`'s own tree, made by its indexer in a slot of `checks`' pool or as the engine's index source gives it, kept as blobs and keyed by `code`, the tree of the code `tip` holds. An indexer that cannot index the tip's files makes none.
    pub(crate) fn index(
        &self,
        repository: &Repository,
        checks: &Checks,
        tip: &ViewCommit,
        code: TreeId,
    ) -> Result<IndexMade, CarryError> {
        let source = &self.index;
        let tree = repository.at(tip)?;
        let mut blobs = BTreeMap::new();
        let indexers = self.layers.in_use().indexers();
        for (name, indexer) in indexers.filter(|(_, indexer)| indexer.indexes(&tree)) {
            let blob = match source {
                IndexSource::Given(given) => match given.failure() {
                    Some(why) => {
                        return Err(CarryError(Carried::Index {
                            tool: indexer.name(),
                            why,
                        }));
                    }
                    None => repository.put(&Written::empty())?,
                },
                IndexSource::Indexers => {
                    match checks.slot_output(tip, |dir, out| indexer.command(dir, out))? {
                        SlotOutput::Wrote(blob) => blob,
                        SlotOutput::Nothing(printed) => {
                            return Err(CarryError(Carried::Index {
                                tool: indexer.name(),
                                why: indexer.failure(printed.out(), printed.err()),
                            }));
                        }
                    }
                }
            };
            blobs.insert(name.clone(), blob);
        }
        Ok(IndexMade {
            code,
            tip: tip.clone(),
            blobs,
            read: IndexRead::default(),
        })
    }
}

/// What a revision owes, read off the owner.
#[derive(Clone, Debug)]
pub(crate) struct Look {
    works: Works,
    stale: Vec<RepoEntry>,
    adopted: Vec<RepoEntry>,
    owed: BTreeSet<LayerUnit>,
}

impl Look {
    /// The outputs that owe work, by their record or by their layer's reading, for a finding that names them.
    #[must_use]
    pub(crate) fn stale(&self) -> Vec<RepoEntry> {
        self.stale.clone()
    }

    /// The deliverables whose outputs owe work, which a pass's batches over other deliverables do not hold.
    #[must_use]
    pub(crate) fn stale_deliverables(&self) -> BTreeSet<fair_base::NodeKey> {
        (self.owed.iter()).map(|at| at.stage.deliverable).collect()
    }

    /// The outputs an import would adopt, which a dry run shows and whose presence asks for an import.
    #[must_use]
    pub(crate) fn adopted(&self) -> Vec<RepoEntry> {
        self.adopted.clone()
    }

    /// Deliverables whose active `runs_docs` layer declared at least one unit at this revision.
    #[must_use]
    pub(crate) fn doc_deliverables(&self) -> Vec<fair_base::NodeKey> {
        let mut docs = Vec::new();
        for (stage, work) in self.works.iter() {
            if stage.layer.facts().runs_docs
                && !work.units().is_empty()
                && !docs.contains(&stage.deliverable)
            {
                docs.push(stage.deliverable);
            }
        }
        docs
    }

    /// The run that writes again the outputs whose paths the failed checks name, leaving out what the fixes `read` began since its last other change woke; none when it wakes nothing new. Failing `cargo_doc_*`, `cargo_doctest_*`, and pure doc-lint checks route to `runs_docs` stages granting the failing path rather than `bodies`. The host plans it as [`crate::Ask::Fix`].
    #[must_use]
    pub(crate) fn fix(
        &self,
        read: &crate::state::StateRead<'_>,
        failed: &[CheckResult],
    ) -> Option<Fix> {
        let doc_granters =
            |path: &RepoPath| -> Vec<(&fair_layer::engine::Stage, &fair_layer::UnitKey)> {
                self.works
                    .granters(path)
                    .into_iter()
                    .filter(|(stage, _)| stage.layer.facts().runs_docs)
                    .collect()
            };
        let failing = CheckResult::failing(
            failed,
            |path| !self.works.writers(path).is_empty() || !doc_granters(path).is_empty(),
            |_| false,
        );
        let fixed = read.owed().fixed();
        let mut woke_non_doc: BTreeSet<LayerUnit> = BTreeSet::new();
        let mut woke_doc: BTreeSet<LayerUnit> = BTreeSet::new();
        let mut non_doc_paths: BTreeSet<RepoPath> = BTreeSet::new();
        let mut doc_paths: BTreeSet<RepoPath> = BTreeSet::new();
        for result in failed {
            if !result.outcome().failed() {
                continue;
            }
            let one = CheckResult::failing(
                std::slice::from_ref(result),
                |path| !self.works.writers(path).is_empty() || !doc_granters(path).is_empty(),
                |_| false,
            );
            let routes_to_docs = is_doc_or_doc_lint_failure(result);
            for path in one.paths() {
                if routes_to_docs {
                    let dg = doc_granters(path);
                    if !dg.is_empty() {
                        for (stage, unit) in dg {
                            let layer_unit = LayerUnit::of(stage, unit.clone());
                            if !fixed.contains(&layer_unit) {
                                woke_doc.insert(layer_unit);
                                doc_paths.insert(path.clone());
                            }
                        }
                        continue;
                    }
                }
                for (stage, unit) in self.works.writers(path) {
                    let layer_unit = LayerUnit::of(stage, unit.clone());
                    if !fixed.contains(&layer_unit) {
                        woke_non_doc.insert(layer_unit);
                        non_doc_paths.insert(path.clone());
                    }
                }
            }
        }
        // When both code (`bodies`) and doc (`comments`) failures occur on different paths, fix
        // the code failures first so `Works::scope` does not take the Cartesian product of
        // `paths x layers`; any remaining doc failure wakes `comments` cleanly on the next settle.
        let (woke, selected_paths, layers) = if !woke_non_doc.is_empty() {
            (woke_non_doc, non_doc_paths, Vec::new())
        } else if !woke_doc.is_empty() {
            let layers = woke_doc
                .iter()
                .map(|at| at.stage.layer.clone())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            (woke_doc, doc_paths, layers)
        } else {
            return None;
        };
        let paths: Vec<NamedPath> = (failing.paths().iter())
            .filter(|path| selected_paths.contains(*path))
            .cloned()
            .map(NamedPath::from)
            .collect();
        Some(Fix {
            rerun: Rerun {
                paths,
                layers,
                note: Some(crate::RunNote::Failing(failing)),
                ..Rerun::default()
            },
            woke,
        })
    }
}

/// Whether `text` names any lint in [`fair_layer::DEFERRED_DOC_LINTS`].
fn cites_deferred_doc_lint(text: &str) -> bool {
    fair_layer::DEFERRED_DOC_LINTS.iter().any(|lint| {
        text.contains(lint)
            || text.contains(&lint.replace('_', "-"))
            || lint
                .strip_prefix("clippy::")
                .is_some_and(|bare| text.contains(bare) || text.contains(&bare.replace('_', "-")))
    })
}

/// Whether `result` is a failing built-in `cargo_doc_*` / `cargo_doctest_*` check or a pure
/// documentation-lint failure where every non-summary `error:` diagnostic cites a lint in
/// [`fair_layer::DEFERRED_DOC_LINTS`] (preventing mixed non-doc lint/test failures from routing to
/// a `Comments`-only layer).
fn is_doc_or_doc_lint_failure(result: &CheckResult) -> bool {
    if !result.outcome().failed() {
        return false;
    }
    let check_name = result.check().to_string();
    if check_name.starts_with("cargo_doc_") || check_name.starts_with("cargo_doctest_") {
        return true;
    }
    is_pure_doc_lint_excerpt(&result.excerpt().to_string())
}

/// Whether a check excerpt reports only deferred documentation lints and no compile, test, or
/// non-doc lint diagnostics.
fn is_pure_doc_lint_excerpt(excerpt: &str) -> bool {
    if excerpt.contains("error[E") || excerpt.contains("test result: FAILED") {
        return false;
    }
    let mut blocks: Vec<String> = Vec::new();
    let mut current: Option<String> = None;
    for line in excerpt.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("error:") || trimmed.starts_with("error[") {
            if let Some(prev) = current.take() {
                blocks.push(prev);
            }
            if trimmed.starts_with("error: could not compile")
                || trimmed.starts_with("error: aborting due to")
            {
                continue;
            }
            current = Some(line.to_owned());
        } else if let Some(buf) = current.as_mut() {
            buf.push('\n');
            buf.push_str(line);
        }
    }
    if let Some(prev) = current.take() {
        blocks.push(prev);
    }
    if blocks.is_empty() {
        return cites_deferred_doc_lint(excerpt);
    }
    blocks.iter().all(|block| cites_deferred_doc_lint(block))
}

/// The outputs `changed` touched that depart from what the design's copy states, over `revision` with its `works`, each stage asked of its deliverable's alone.
fn departing_over(
    revision: &Revision<'_>,
    works: &Works,
    changed: &[RepoPath],
) -> Result<Vec<Departing>, CarryError> {
    let mut out = Vec::new();
    for stage_at in revision.stages() {
        let failed = |e| CarryError(Carried::Layer(stage_at.stage().layer.name().clone(), e));
        let ours = works.paths_of(stage_at.stage().deliverable).paths(changed);
        out.extend(stage_at.departing(&ours).map_err(failed)?);
    }
    Ok(out)
}

/// The run a failed settle asks, with the units it wakes, which its begin records in the carrying state; it is saved with the change that asks it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Fix {
    rerun: Rerun,
    woke: BTreeSet<LayerUnit>,
}

impl Fix {
    /// The run.
    #[must_use]
    pub(crate) fn rerun(&self) -> &Rerun {
        &self.rerun
    }

    /// The units it wakes.
    pub(crate) fn woke(&self) -> &BTreeSet<LayerUnit> {
        &self.woke
    }
}

/// Each stage's outline, in layer order, then the design's order, over the findings of the design check the engine runs itself.
impl fair_project::Outlines for Engine {
    fn outlines(
        &self,
        folder: &Folder,
        parts: &BTreeSet<PartKey>,
    ) -> Result<Vec<Outlined>, FindingWords> {
        (self.outlined(folder, parts)).map_err(|why| fair_base::OwnWords::words(&why))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pure_doc_lint_routes_to_docs_while_mixed_lint_routes_to_code() {
        let pure = "error: missing documentation for a function\n --> pkg/src/lib.rs:1:1\n  = note: `#[deny(missing_docs)]` on by default\nerror: could not compile `pkg` (lib) due to 1 previous error\n";
        assert!(is_pure_doc_lint_excerpt(pure));

        let mixed = "error: unused variable: `x`\n --> pkg/src/lib.rs:2:9\n  = note: `#[deny(unused_variables)]` on by default\n\nerror: missing documentation for a function\n --> pkg/src/lib.rs:1:1\n  = note: `#[deny(missing_docs)]` on by default\nerror: could not compile `pkg` (lib) due to 2 previous errors\n";
        assert!(!is_pure_doc_lint_excerpt(mixed));
    }
}
