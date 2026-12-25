//! The builds of the job's own commits, each a read through the engine's one
//! writer of trees onto the commit it read, and the moves that begin a
//! build's land and take how a land ended: each kind's record step, in the
//! one move that takes the journal's outcome.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use fair_base::{RepoEntry, RepoPath};
use fair_layer::engine::StatedUnit as _;
use fair_layer::{Writes, Written};
use fair_project::{
    Cause, LandRun, Landing, MovedLand, NewMessage, Repository, Snapshot, ViewCommit,
};
use fair_propagate::{CarryRecord, Rows};
use fair_run::Checks;

use crate::error::Carried;
use crate::job::{
    Begun, Build, BuildOf, Built, Flight, LandAsk, LandRan, LandReason, Leaving, Ran, Unbuilt,
};
use crate::land::KeptLand;
use crate::slot::{Action, Next, Said, SeatMove, Settling, TaskEnded, told};
use crate::state::StateRead;
use crate::trees::{self, WrittenBy};
use crate::{CarryError, Carrying, ChangeId, Engine, Rerun};

/// The message of a commit of the job's own: `subject`, with the trailer of `reason`.
fn message(subject: &str, reason: LandReason) -> NewMessage {
    todo!()
}

/// A build that changes no file of `head`, which closes at its begin.
fn closes(head: &ViewCommit, leaving: Leaving, owed: Option<BuildOf>) -> Build {
    todo!()
}

/// A build of what `tree` holds over `head`, as `subject` for `reason`, which leaves `leaving`.
fn built(
    repository: &Repository,
    (tree, head): (&Snapshot<'_>, &ViewCommit),
    (subject, reason): (&str, LandReason),
    leaving: Leaving,
    owed: Option<BuildOf>,
) -> Result<Build, CarryError> {
    todo!()
}

impl StateRead<'_> {
    /// The build `of` asks over `head`, read off the owner.
    pub(crate) fn build_own(
        &self,
        engine: &Engine,
        repository: &Repository,
        checks: &Checks,
        of: &BuildOf,
        head: &ViewCommit,
    ) -> Result<Build, CarryError> {
        todo!()
    }

    /// The open rows that wait, written over the rows at `head` with its rows that recheck read again against `head`'s design check, which `checks` keeps or runs, and the hand edits a follow kept recorded at the blob the follow read.
    fn rows(
        &self,
        engine: &Engine,
        repository: &Repository,
        checks: &Checks,
        head: &ViewCommit,
    ) -> Result<Build, CarryError> {
        todo!()
    }

    /// `tree`, which stands on `head`, with its rows stamped and what each layer writes where the hand edits that wait land, and its record with what waits counted in it.
    fn waiting_landed<'r>(
        &self,
        engine: &Engine,
        (repository, head): (&'r Repository, &ViewCommit),
        tree: &Snapshot<'r>,
    ) -> Result<KeptLand<'r>, CarryError> {
        todo!()
    }

    // The settle machinery has matched each result to its ask on this tip. Never
    // reuse a worker run, a partial check or a result from before the branch moved.
    fn resolve_diagnostics(
        repository: &Repository,
        at: &ViewCommit,
        heard: &[fair_run::CheckResult],
        of: &BuildOf,
    ) -> Result<Option<Build>, CarryError> {
        todo!()
    }

    /// The settle's checks at `at` passed, and its design check finds `rows` that no row holds: a commit that opens them, on which the tip settles, since no check reads the open rows.
    fn settle_rows(
        engine: &Engine,
        repository: &Repository,
        at: &ViewCommit,
        rows: Vec<crate::Row>,
        of: &BuildOf,
    ) -> Result<Build, CarryError> {
        todo!()
    }

    /// Completes the settle's checks at `at` by checking what the tip still owes.
    fn settle_checks(
        repository: &Repository,
        at: &ViewCommit,
        owed: Option<BuildOf>,
    ) -> Result<Build, CarryError> {
        todo!()
    }

    /// What the tip owes when it would settle at `at`, whose tree is `tree`: the open rows [`crate::Rows::standing`] gives for the nodes [`fair_lang::Design::changed_nodes`] gives since the job's fork. Nothing where the design at either end does not read.
    pub(crate) fn owing(
        repository: &Repository,
        at: &ViewCommit,
        tree: &Snapshot<'_>,
    ) -> Result<Owing, CarryError> {
        todo!()
    }

    /// The commit of the ids rows the design at `head` lacks, with a key minted for each node that has none, its edited unnamed nodes keyed as the design at the tip `tip` had them; none when it lacks none, or a design that does not read leaves nothing to key.
    pub(crate) fn ids(
        repository: &Repository,
        tip: &ViewCommit,
        head: &ViewCommit,
    ) -> Result<Option<Built>, CarryError> {
        todo!()
    }

    /// The reverse of the edit under way's commits on `head`, which runs what it leaves stale.
    fn revert_edit(&self, repository: &Repository, head: &ViewCommit) -> Result<Build, CarryError> {
        todo!()
    }

    /// The revert of the landed change `change` on `head`: a three-way merge from what it landed to what it was built on, with the open rows it opened taken back and those it closed brought back.
    fn undo(
        repository: &Repository,
        head: &ViewCommit,
        change: ChangeId,
    ) -> Result<Build, CarryError> {
        todo!()
    }
}

/// Beginning a build's land, and taking how it ended.
impl Carrying {
    /// Takes what a build of `of` gave: begins the land of a commit, or answers why there is none.
    pub(crate) fn take_build(&mut self, next: &mut Next, of: &BuildOf, gave: Build) {
        todo!()
    }

    /// Begins `built`'s land, read while the land machine was free over the parts its kind reads as they stand, or closes now one that changes no file.
    pub(crate) fn begin_land(&mut self, next: &mut Next, built: Built) {
        todo!()
    }

    /// Answers a build that gave no commit.
    fn unbuilt(&mut self, next: &mut Next, of: &BuildOf, why: Unbuilt) {
        todo!()
    }

    /// Takes how the land in flight ran: its kind's record step when it moved, a person's decision when git refused it over a person's edits, a build again when it did not move, or the journal's read again at the next look.
    pub(crate) fn land_ran(&mut self, ran: LandRan) -> Next {
        todo!()
    }

    /// The record step of `begun`'s land, which moved the branch as `moved`, or closed at its begin with none: the land machine frees, the tip moves, and what the land leaves stands by its kind.
    fn record(&mut self, next: &mut Next, begun: Begun, moved: Option<&MovedLand>) {
        todo!()
    }

    /// Updates tip, live head and settle state after a land moved the job branch onto `at` from `onto`.
    fn record_moved(&mut self, at: &ViewCommit, onto: &ViewCommit) {
        todo!()
    }
}

/// What a tip owes when it would settle, which [`Carrying::stand`] acts on.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Owing {
    /// The major disagreement rows that stand on a node the job added or changed.
    pub(crate) rows: Vec<crate::RowId>,
}
