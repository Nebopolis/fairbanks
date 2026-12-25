//! What a person reads of a job with no host: `attention`, what waits on
//! them, and `why`, why a line reads as it does. Both read the job's saved
//! state and event log as a host would restore them, and the rows at HEAD,
//! into the host's typed documents, which hold the owners' values.

use std::num::NonZeroUsize;

use fair_base::{RepoPath, SaidFailure};
use fair_carry::{CarryError, Carrying, ChangeId, Engine, LandReason, Row, Rows, RowsRead};
use fair_project::{Blamed, Repository, ViewCommit};
use fair_protocol::events::Event;

use super::super::store::Store;
use crate::documents::Unshown;
use crate::error::StateUnread;
use crate::events::Events;
use crate::state::Runtime;
use crate::{Attention, Error, WhyLine};

/// The job a checkout saved: the engine's state read again over its repository, or why it is not to be had, and the event log.
struct Saved {
    carrying: Option<Carrying>,
    unread: Option<StateUnread>,
    events: Events,
}

impl Saved {
    /// The job saved in `runtime`, read over `repo` with `engine`.
    fn read(runtime: &Runtime, engine: &Engine, repo: &Repository) -> Result<Saved, Error> {
        todo!()
    }
}

/// What waits on a person in the job of `repo`: rows that need an edit on a concrete layer, the engine's open decisions from its saved state, the host's open events, the other open rows, what holds the job from settling, and the rulings a later one reversed.
pub(crate) fn attention(
    repo: &Repository,
    engine: &Engine,
    runtime: &Runtime,
) -> Result<Attention, Error> {
    todo!()
}

/// Why line `line` of `path` reads as it does: the repository's blame of it with the cause its land names, the rulings the event log holds on the change that landed it, and, with no cause, the open rows on its path.
pub(crate) fn why(
    repo: &Repository,
    engine: &Engine,
    runtime: &Runtime,
    path: &RepoPath,
    line: NonZeroUsize,
) -> Result<WhyLine, Error> {
    todo!()
}

/// The open rows of the rows file at HEAD, none before the first commit, and what of the file does not read.
fn rows_at_head(repo: &Repository) -> (Vec<Row>, Vec<Unshown>) {
    todo!()
}

/// The rulings the log holds on the change that landed as one of `commits`.
fn rulings_on(events: &Events, commits: &[ViewCommit]) -> Vec<Event> {
    todo!()
}
