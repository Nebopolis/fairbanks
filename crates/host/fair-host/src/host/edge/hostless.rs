//! What a person reads of a job with no host: `attention`, what waits on
//! them, and `why`, why a line reads as it does. Both read the job's saved
//! state and event log as a host would restore them, and the rows at HEAD,
//! into the host's typed documents, which hold the owners' values.

use std::num::NonZeroUsize;

use fair_base::RepoPath;
use fair_carry::{Carrying, ChangeId, Engine, LandReason, Row, Rows};
use fair_project::{Blamed, Repository, ViewCommit};
use fair_protocol::events::Event;

use super::super::store::Store;
use crate::error::StateUnread;
use crate::events::Events;
use crate::state::Runtime;
use crate::{Attention, Error, WhyLine};

/// The job a checkout saved: the engine's state read again over its repository, when it reads, why the state file does not read when it does not, and the event log.
struct Saved {
    carrying: Option<Carrying>,
    unread: Option<StateUnread>,
    events: Events,
}

impl Saved {
    /// The job saved in `runtime`, read over `repo` with `engine`.
    fn read(runtime: &Runtime, engine: &Engine, repo: &Repository) -> Result<Saved, Error> {
        let mut events = Events::read(runtime)?;
        match Store::peek(runtime) {
            Ok(read) => {
                events.replay(read.outbox);
                let carrying = read
                    .carrying
                    .and_then(|saved| saved.restore(engine, repo).ok());
                Ok(Saved {
                    carrying,
                    unread: None,
                    events,
                })
            }
            Err(why) => Ok(Saved {
                carrying: None,
                unread: Some(why),
                events,
            }),
        }
    }
}

/// What waits on a person in the job of `repo`: rows that need an edit on a concrete layer, the engine's open decisions from its saved state, the host's open events, the other open rows, what holds the job from settling, and the rulings a later one reversed.
pub(crate) fn attention(
    repo: &Repository,
    engine: &Engine,
    runtime: &Runtime,
) -> Result<Attention, Error> {
    let saved = Saved::read(runtime, engine, repo)?;
    let mut rows = rows_at_head(repo);
    if let Some(carrying) = &saved.carrying {
        rows.extend(carrying.slot().rows_waiting());
    }
    let (concrete, other): (Vec<Row>, Vec<Row>) =
        (rows.into_iter()).partition(|row| row.kind().concrete_edit());
    let decisions =
        (saved.carrying.as_ref()).map_or_else(Vec::new, |carrying| carrying.slot().decisions());
    let open = (saved
        .events
        .open(saved.carrying.as_ref().map(Carrying::slot)))
    .map(|record| record.event().clone())
    .collect();
    let holds = (saved.carrying.as_ref())
        .and_then(|carrying| carrying.slot().change().map(|change| change.id()));
    let reversed = (saved.events.iter())
        .filter_map(|later| {
            let ruled = later.event().fact().as_ruled()?;
            let earlier = saved.events.find(ruled.reverses?)?;
            Some((later.event().clone(), earlier.event().clone()))
        })
        .collect();
    Ok(Attention {
        concrete,
        decisions,
        open,
        other,
        holds,
        reversed,
        unread: saved.unread,
    })
}

/// Why line `line` of `path` reads as it does: the repository's blame of it with the cause its land names, the rulings the event log holds on the change that landed it, and, with no cause, the open rows on its path.
pub(crate) fn why(
    repo: &Repository,
    engine: &Engine,
    runtime: &Runtime,
    path: &RepoPath,
    line: NonZeroUsize,
) -> Result<WhyLine, Error> {
    let blamed: Blamed<LandReason> = repo.blame(path, line.get())?;
    let read_messages = (blamed.cause.as_ref()).map_or_else(Vec::new, |cause| {
        cause
            .read_commits()
            .iter()
            .map(|commit| {
                let message = (repo.line_of(commit).ok()).and_then(|line| repo.message(&line).ok());
                (commit.clone(), message)
            })
            .collect()
    });
    let saved = Saved::read(runtime, engine, repo)?;
    let landed = blamed.read_commits(repo);
    let rows = if blamed.cause.is_none() {
        (rows_at_head(repo).into_iter())
            .filter(|row| row.at().path() == Some(path))
            .collect()
    } else {
        Vec::new()
    };
    Ok(WhyLine {
        path: path.clone(),
        line,
        blamed,
        read_messages,
        rulings: rulings_on(&saved.events, &landed),
        rows,
        unread: saved.unread,
    })
}

/// The open rows of the rows file at HEAD; none when it does not read.
fn rows_at_head(repo: &Repository) -> Vec<Row> {
    let Ok(head) = repo.head() else {
        return Vec::new();
    };
    (repo.at(&head).ok())
        .and_then(|at| Rows::at(&at).ok())
        .map_or_else(Vec::new, |read| read.rows.iter().cloned().collect())
}

/// The rulings the log holds on the change that landed as one of `commits`.
fn rulings_on(events: &Events, commits: &[ViewCommit]) -> Vec<Event> {
    let landed: Vec<(fair_protocol::EventId, ChangeId)> = (events.iter())
        .filter_map(|record| {
            record
                .event()
                .fact()
                .landed_change()
                .filter(|(_, at)| commits.contains(at))
                .map(|(change, _)| (record.event().id(), change))
        })
        .collect();
    if landed.is_empty() {
        return Vec::new();
    }
    let spans: Vec<(fair_protocol::EventId, fair_protocol::EventId, ChangeId)> = landed
        .into_iter()
        .map(|(landed_id, change)| {
            let began_id = (events.iter())
                .find(|record| {
                    record.event().id() <= landed_id
                        && record.event().fact().began_change() == Some(change)
                })
                .map_or(fair_protocol::EventId::FIRST, |record| record.event().id());
            (began_id, landed_id, change)
        })
        .collect();
    (events.iter())
        .filter(|record| {
            let id = record.event().id();
            let Some(ruled) = record.event().fact().as_ruled() else {
                return false;
            };
            let by_change = ruled
                .made
                .change()
                .is_some_and(|c| spans.iter().any(|(_, _, change)| *change == c));
            let in_span = spans
                .iter()
                .any(|(began, landed, _)| id >= *began && id <= *landed);
            by_change || in_span
        })
        .map(|record| record.event().clone())
        .collect()
}
