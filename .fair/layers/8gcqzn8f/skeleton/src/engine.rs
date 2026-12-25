use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use fair_base::{BlobId, NamedPath, ObjectId, Outlined, PartKey, RepoEntry, RepoPath, TreeId};
use fair_lang::{Design, FindingWords, KindName, Kinds, LayerName};
use fair_layer::engine::{LayerInUse, Revision};
use fair_layer::{Found, Index, Runs, Written};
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
        todo!()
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
        todo!()
    }

    /// How many indexes it gave.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn made(&self) -> u64 {
        todo!()
    }

    fn given(&self) -> std::sync::MutexGuard<'_, IndexGiven> {
        todo!()
    }

    /// The failure set, if any, or else one more index given.
    fn failure(&self) -> Option<fair_base::CrateWords> {
        todo!()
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
        todo!()
    }

    /// Each kind's index, read from its blob and decoded the first time.
    pub(crate) fn indexes(
        &self,
        repository: &Repository,
    ) -> Result<&BTreeMap<KindName, Index>, CarryError> {
        todo!()
    }
}

/// Each kind's index of an [`IndexMade`], decoded once and shared by every copy of the state.
#[derive(Clone, Default)]
pub(crate) struct IndexRead(Arc<OnceLock<BTreeMap<KindName, Index>>>);

impl std::fmt::Debug for IndexRead {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        todo!()
    }
}

/// Every read of one index's blobs is alike.
impl PartialEq for IndexRead {
    fn eq(&self, _: &IndexRead) -> bool {
        todo!()
    }
}

impl Eq for IndexRead {}

/// The code index the state keeps, each kind's decoded once, as plans, tasks and passes give it to a layer.
#[derive(Clone, Copy)]
pub(crate) struct Indexes<'c>(Option<&'c BTreeMap<KindName, Index>>);

impl<'c> Indexes<'c> {
    /// No index.
    pub(crate) const NONE: Indexes<'static> = Indexes(None);

    /// The index `read`.
    pub(crate) fn of_read(read: &'c BTreeMap<KindName, Index>) -> Indexes<'c> {
        todo!()
    }

    /// The index of the kind whose layers hold `layer`, when the state keeps one.
    pub(crate) fn of(self, layer: &LayerInUse) -> Option<&'c Index> {
        todo!()
    }

    /// Each kind's index as a borrowed map for a plan's order calls.
    pub(crate) fn as_map(self) -> BTreeMap<KindName, &'c Index> {
        todo!()
    }
}

/// The tip and the index blobs.
impl fair_base::Parts<ObjectId> for IndexMade {
    fn parts(&self, each: &mut dyn FnMut(ObjectId)) {
        todo!()
    }
}

/// The kinds of deliverable the engine carries, those of the targets it is given, with their layers in order, and the kinds of rows the host raises; a copy shares them.
#[derive(Clone)]
pub struct Engine {
    layers: Layers,
    index: IndexSource,
    #[cfg(test)]
    works_before_reads: Arc<std::sync::atomic::AtomicUsize>,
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
    todo!()
}

impl Engine {
    /// The engine of the kinds `targets` declare.
    ///
    /// # Errors
    /// The kinds do not read or share a name, a layer's name or a code, two row kinds take one head, two layers take holds that name none, two layers of one kind judge one role, a layer sets `runs_docs` without `runs_checks` or while deferring doc lints, two layers apply one kind of row, or a kind keeps its state where another does.
    pub fn new(targets: &[Box<dyn Target>]) -> Result<Engine, CarryError> {
        todo!()
    }

    /// How many times [`Engine::works_before`] read the edit-start works since this engine was created.
    #[cfg(test)]
    pub(crate) fn works_before_reads(&self) -> usize {
        todo!()
    }

    /// The engine with the tip's code index made as `source` says, in place of each target's indexer.
    #[must_use]
    pub fn indexed_by(self, source: IndexSource) -> Engine {
        todo!()
    }

    /// The engine for a project whose checks this machine gives the environment `env`, which its layers read as [`fair_layer::Over::check_env`].
    #[must_use]
    pub fn with_check_env(self, env: &[(String, String)]) -> Engine {
        todo!()
    }

    /// The layers in use.
    pub(crate) fn layers(&self) -> &Layers {
        todo!()
    }

    /// The whole design check over the kinds in use, which a job's checks run and the design check of a folder runs.
    #[must_use]
    pub fn design_check(&self) -> DesignCheck {
        todo!()
    }

    /// The outlines the layers in use keep, which the design tool's doc view reads.
    #[must_use]
    pub fn outlines(&self) -> &dyn fair_project::Outlines {
        todo!()
    }

    /// The project `at`, read with its stages and the findings `found` the pages show: the one way the engine reaches a layer over a revision.
    pub(crate) fn read<'a>(&'a self, at: ProjectAt<'a>, found: &'a Found) -> Revision<'a> {
        todo!()
    }

    /// The findings of the design check `run` makes that the deliverables of `design` show, with the layers that show them: none at all, without calling `run`, where no deliverable holds a check code; `None` where the check gave no verdict, which leaves a snapshot as it was.
    pub(crate) fn found_of(
        &self,
        design: &Design,
        run: impl FnOnce() -> Option<DesignRun>,
    ) -> Option<Seen> {
        todo!()
    }

    /// The outlines `parts` name of the folder, read with the findings of a design check the engine runs only where a page that shows findings has a section that states one of `parts`.
    fn outlined(
        &self,
        folder: &Folder,
        parts: &BTreeSet<PartKey>,
    ) -> Result<Vec<Outlined>, CarryError> {
        todo!()
    }

    /// Each layer of the kinds in use that runs as a pass, in order.
    pub(crate) fn passes(&self) -> impl Iterator<Item = &LayerInUse> {
        todo!()
    }

    /// Whether `name` is a layer in use that runs as a pass.
    #[must_use]
    pub fn is_pass_layer(&self, name: &LayerName) -> bool {
        todo!()
    }

    /// Each planned layer's work over each deliverable of its kind at `revision`.
    pub(crate) fn works(revision: &Revision<'_>) -> Result<Works, CarryError> {
        todo!()
    }

    /// The works over `from`, the commit an edit began from, of each planned layer in `only`: called once per missing routed layer set by [`crate::reading::Editing::works_before`] and cached for the edit.
    pub(crate) fn works_before(
        &self,
        repository: &Repository,
        from: &ViewCommit,
        only: &BTreeSet<LayerName>,
        found: &Found,
    ) -> Result<Works, CarryError> {
        todo!()
    }

    /// Each planned layer whose units read or which judges a role of `roles`.
    pub(crate) fn routed_layers(
        &self,
        roles: &BTreeSet<fair_ties::TieRole>,
    ) -> BTreeSet<LayerName> {
        todo!()
    }

    /// The kinds as the language loads over them, with their layers' names and finding codes, which a repository reads designs over.
    #[must_use]
    pub fn kinds(&self) -> &Kinds {
        todo!()
    }

    /// The kinds of rows in use, which the rows file is read against.
    #[must_use]
    pub fn row_kinds(&self) -> RowKinds {
        todo!()
    }

    /// The layers a run may name, in order.
    #[must_use]
    pub fn runnable(&self) -> Vec<LayerName> {
        todo!()
    }

    /// What a revision owes: the record, each layer's work, what is stale and what an import would adopt.
    ///
    /// # Errors
    /// A layer or the record fails.
    pub(crate) fn look(&self, snapshot: &Snapshot<'_>, found: &Found) -> Result<Look, CarryError> {
        todo!()
    }

    /// The look at `snapshot`, and the outputs `changed` touched that depart from what the design's copy states there, read over one revision.
    pub(crate) fn look_departing(
        &self,
        snapshot: &Snapshot<'_>,
        changed: &[RepoPath],
        found: &Found,
    ) -> Result<(Look, Vec<Departing>), CarryError> {
        todo!()
    }

    /// The outputs the carry record at `snapshot` holds, each with the blob it was carried as, which a dry run compares a revision's files with.
    ///
    /// # Errors
    /// The record does not read.
    pub fn carried(
        &self,
        snapshot: &Snapshot<'_>,
    ) -> Result<BTreeMap<RepoPath, BlobId>, CarryError> {
        todo!()
    }

    /// The model the reader of an edit runs on, as the settings at `commit` name it.
    pub(crate) fn reader_model(
        repository: &Repository,
        commit: &ViewCommit,
    ) -> Result<Model, CarryError> {
        todo!()
    }

    /// The rows of the kinds that recheck and that `open` holds, as they hold of `commit`, whose own tree `design` checked: the design check's findings there, those each layer notes, and a dropped cascade's while an output stays stale; a write of the rows closes the open ones these lack. Where the commit's design did not read, which states nothing of it, the open rows stand as they are.
    pub(crate) fn recheck(
        &self,
        repository: &Repository,
        (commit, design): (&ViewCommit, &DesignRun),
        open: &Rows,
        found: &Found,
    ) -> Result<Rows, CarryError> {
        todo!()
    }

    /// The run that applies the suggested edit of `row`: the layer whose facts say it applies the row's kind, over the row's place, with the suggestion as its note; none when no layer in use applies the kind or the row suggests nothing.
    #[must_use]
    pub fn applying(&self, row: &Row) -> Option<Rerun> {
        todo!()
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
        todo!()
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
        todo!()
    }

    /// The commits past the view `tip` up to `head` the job did not land, as the repository reads them, with whether git still has the tip and whether they change any file.
    pub(crate) fn span(
        repository: &Repository,
        tip: &ViewCommit,
        head: &ViewCommit,
    ) -> Result<UnreadSpan, CarryError> {
        todo!()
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
        todo!()
    }

    /// Where a job with no tip on record stands in git, with `first` the layout's first tip when it gives one, else [`Engine::first_tip`] at HEAD: the newest landed point of the job's line from there, past the host's own commits, and the greatest change id the journal holds.
    ///
    /// # Errors
    /// Git or the record fails.
    pub fn standing(
        &self,
        repository: &Repository,
        first: Option<ViewCommit>,
    ) -> Result<FreshStart, CarryError> {
        todo!()
    }

    /// A native job's first tip, which the repository's start takes from its caller: `head` when no carry record stands at `head`, else the commit that last changed the carry record on the line of `head`, stepped back while the outputs it carried lag the record.
    ///
    /// # Errors
    /// Git or the record fails.
    pub fn first_tip(
        &self,
        repository: &Repository,
        head: &ViewCommit,
    ) -> Result<ViewCommit, CarryError> {
        todo!()
    }

    /// Each target's code index of `tip`'s own tree, made by its indexer in a slot of `checks`' pool or as the engine's index source gives it, kept as blobs and keyed by `code`, the tree of the code `tip` holds. An indexer whose code the tip's design does not hold makes none.
    pub(crate) fn index(
        &self,
        repository: &Repository,
        checks: &Checks,
        tip: &ViewCommit,
        code: TreeId,
    ) -> Result<IndexMade, CarryError> {
        todo!()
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
        todo!()
    }

    /// The deliverables whose outputs owe work, which a pass's batches over other deliverables do not hold.
    #[must_use]
    pub(crate) fn stale_deliverables(&self) -> BTreeSet<fair_base::NodeKey> {
        todo!()
    }

    /// The outputs an import would adopt, which a dry run shows and whose presence asks for an import.
    #[must_use]
    pub(crate) fn adopted(&self) -> Vec<RepoEntry> {
        todo!()
    }

    /// Deliverables whose active `runs_docs` layer declared at least one unit at this revision.
    #[must_use]
    pub(crate) fn doc_deliverables(&self) -> Vec<fair_base::NodeKey> {
        todo!()
    }

    /// The run that writes again the outputs whose paths the failed checks name, leaving out what the fixes `read` began since its last other change woke; none when it wakes nothing new. Failing `cargo_doc_*`, `cargo_doctest_*`, and pure doc-lint checks route to `runs_docs` stages granting the failing path rather than `bodies`. The host plans it as [`crate::Ask::Fix`].
    #[must_use]
    pub(crate) fn fix(
        &self,
        read: &crate::state::StateRead<'_>,
        failed: &[CheckResult],
    ) -> Option<Fix> {
        todo!()
    }
}

/// Whether `text` names any lint in [`fair_layer::DEFERRED_DOC_LINTS`].
fn cites_deferred_doc_lint(text: &str) -> bool {
    todo!()
}

/// Whether `result` is a failing built-in `cargo_doc_*` / `cargo_doctest_*` check or a pure
/// documentation-lint failure where every non-summary `error:` diagnostic cites a lint in
/// [`fair_layer::DEFERRED_DOC_LINTS`] (preventing mixed non-doc lint/test failures from routing to
/// a `Comments`-only layer).
fn is_doc_or_doc_lint_failure(result: &CheckResult) -> bool {
    todo!()
}

/// Whether a check excerpt reports only deferred documentation lints and no compile, test, or
/// non-doc lint diagnostics.
fn is_pure_doc_lint_excerpt(excerpt: &str) -> bool {
    todo!()
}

/// The outputs `changed` touched that depart from what the design's copy states, over `revision` with its `works`, each stage asked of its deliverable's alone.
fn departing_over(
    revision: &Revision<'_>,
    works: &Works,
    changed: &[RepoPath],
) -> Result<Vec<Departing>, CarryError> {
    todo!()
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
        todo!()
    }

    /// The units it wakes.
    pub(crate) fn woke(&self) -> &BTreeSet<LayerUnit> {
        todo!()
    }
}

/// Each stage's outline, in layer order, then the design's order, over the findings of the design check the engine runs itself.
impl fair_project::Outlines for Engine {
    fn outlines(
        &self,
        folder: &Folder,
        parts: &BTreeSet<PartKey>,
    ) -> Result<Vec<Outlined>, FindingWords> {
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pure_doc_lint_routes_to_docs_while_mixed_lint_routes_to_code() {
        todo!()
    }
}
