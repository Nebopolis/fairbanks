//! A review's calls: the dry run of a revision or a diff on HEAD, a
//! reviewer's launch, range and brief, its findings and its end. A reviewer
//! reads its range and inputs through its brief, so the host writes no input
//! file.

use std::collections::BTreeSet;

use fair_base::{OwnWords as _, RepoPath};
use fair_carry::{Engine, LandReason, ReviewEnd, ReviewStart, ReviewTaken, Row, Rows};
use fair_project::{CommitMessage, PathRule, Report, Repository, Snapshot, ViewCommit};
use fair_protocol::events::Event;
use fair_protocol::statements::{ReviewOf, ReviewRange};
use fair_protocol::views::{Brief, DryRun, ReviewBrief, ReviewReply};
use fair_protocol::{CallRefused, Caller, Error, calls};

use super::super::review::{Range, Review};
use super::super::{Host, Shared};
use crate::events::Events;

/// What a dry run reads in place of HEAD.
enum Tried {
    /// The commits up to a revision, which shares history with HEAD.
    Rev(fair_project::Rev),
    /// A unified diff applied to HEAD.
    Diff(fair_project::Patch),
}

/// `review`: a dry run of a revision or a diff, or a reviewer of a range.
pub(super) fn review(host: &Host, call: calls::Review) -> Result<ReviewReply, Error> {
    let job = &host.shared.job;
    let range = match call.of {
        ReviewOf::Rev(rev) => {
            return Ok(ReviewReply::DryRun(dry_run(&host.shared, Tried::Rev(rev))?));
        }
        ReviewOf::Diff(diff) => {
            return Ok(ReviewReply::DryRun(dry_run(
                &host.shared,
                Tried::Diff(diff),
            )?));
        }
        ReviewOf::Reviewer(ReviewRange::Next) => Range {
            start: ReviewStart::Next,
            to: None,
        },
        ReviewOf::Reviewer(ReviewRange::Between { from, to }) => {
            let resolve = |rev: Option<fair_project::Rev>| -> Result<Option<ViewCommit>, Error> {
                let Some(rev) = rev else {
                    return Ok(None);
                };
                let code = (job.repo.code_at(&rev)).map_err(crate::Error::from)?;
                Ok(Some(job.repo.read_of(&code).map_err(crate::Error::from)?))
            };
            Range {
                start: ReviewStart::Chosen(resolve(from)?),
                to: resolve(to)?,
            }
        }
    };
    let asked = host.on_owner(move |owner, promise| {
        owner.review(&range, Some(Box::new(move |_, asked| promise.keep(asked))));
    })?;
    Ok(ReviewReply::Reviewer(asked))
}

/// What `tried` would open, import and change over HEAD, with nothing written: the design check's findings HEAD lacks, the outputs the running change writes that it changes, what an import would adopt, the carried outputs it changes and how the code it changes departs from the design's copy.
fn dry_run(shared: &Shared, tried: Tried) -> Result<DryRun, Error> {
    let job = &shared.job;
    let (repo, engine) = (&job.repo, &job.engine);
    let head = repo.head().map_err(crate::Error::from)?;
    let at = repo.at(&head).map_err(crate::Error::from)?;
    let tree = match tried {
        Tried::Rev(rev) => {
            let code = repo.code_at(&rev).map_err(crate::Error::from)?;
            let laid = repo.laid(&head).map_err(crate::Error::from)?;
            if (repo
                .merge_base(&laid.code, &code)
                .map_err(crate::Error::from)?)
            .is_none()
            {
                return Err(Error::from(CallRefused::Unrelated));
            }
            let read = repo.read_of(&code).map_err(crate::Error::from)?;
            repo.at(&read).map_err(crate::Error::from)?
        }
        #[expect(
            clippy::disallowed_methods,
            reason = "a person's own diff, read for a dry run and never committed"
        )]
        Tried::Diff(diff) => at.patched(&diff).map_err(crate::Error::from)?,
    };
    Ok(dry_run_over(shared, engine, (&at, &tree))?)
}

/// The dry run of `tree` over HEAD's files `at`.
fn dry_run_over(
    shared: &Shared,
    engine: &Engine,
    (at, tree): (&Snapshot<'_>, &Snapshot<'_>),
) -> Result<DryRun, crate::Error> {
    let repo = &shared.job.repo;
    let changed: Vec<RepoPath> = tree.since(at)?.into_keys().collect();
    let (imports, departures) = shared.now().carrying.preview_look(engine, tree, &changed)?;
    let carried = engine.carried(at)?;
    let mut rewrites = Vec::new();
    for path in &changed {
        let Some(was) = carried.get(path) else {
            continue;
        };
        let now = tree.blob(path)?;
        if now.as_ref() != Some(was) {
            rewrites.push((path.clone(), now.is_none()));
        }
    }
    let writes = shared.now().carrying.writes(engine, repo)?;
    let check = engine.design_check();
    let found = |snapshot: &Snapshot<'_>| -> Result<Vec<Row>, crate::Error> {
        let run = check.check(snapshot.at()?)?;
        Ok(run.findings()?.iter().filter_map(Row::found).collect())
    };
    let was: BTreeSet<fair_carry::RowId> = found(at)?.iter().map(Row::id).collect();
    let findings = (found(tree)?.into_iter())
        .filter(|row| !was.contains(&row.id()))
        .collect();
    Ok(DryRun {
        findings,
        runs_again: changed
            .iter()
            .filter(|path| writes.contains(*path))
            .cloned()
            .collect(),
        imports,
        rewrites,
        departures,
    })
}

/// The brief of the running review `review`: its range, changed files, commit messages, decision log, open rows it reaches, rules waiting on review, and design view.
pub(super) fn review_brief(host: &Host, review: &Review) -> Result<Brief, Error> {
    let job = &host.shared.job;
    let repo = &job.repo;
    let now_pub = host.shared.now();
    let (was, now) = (
        repo.at(&review.from()).map_err(crate::Error::from)?,
        repo.at(&review.tip()).map_err(crate::Error::from)?,
    );
    let left_out: Vec<PathRule> = (fair_carry::engine_files().into_iter())
        .map(PathRule::file)
        .collect();
    let changed = now
        .stat_since(&was, &left_out)
        .map_err(crate::Error::from)?;
    let design_view = now.design().map_err(crate::Error::from)?.review(
        was.design().map_err(crate::Error::from)?,
        &now.at().map_err(crate::Error::from)?.notes(),
        &was.at().map_err(crate::Error::from)?.notes(),
    );
    let design = design_view.words().widen();
    let running = review.change();
    let reads_all = review.whole() && running.is_none();
    let slot = now_pub.carrying.slot();
    Ok(Brief::Review(ReviewBrief {
        running,
        from: review.from(),
        to: review.tip(),
        fork: review.fork().clone(),
        mismatches: (review.mismatches().iter())
            .filter_map(|id| Some((*id, slot.mismatch(*id)?.to_owned())))
            .collect(),
        changed,
        messages: messages(repo, (review.from_on(), review.on(), review.fork()))?,
        decisions: decision_events(&now_pub.events),
        rows: rows_reached(&job.engine, (&was, &now), reads_all)?,
        design,
    }))
}

/// The decision log and settle events a reviewer reads.
fn decision_events(events: &Events) -> Vec<Event> {
    (events.iter())
        .map(crate::events::EventRecord::event)
        .filter(|event| event.is_review_decision())
        .cloned()
        .collect()
}

/// The original messages of the range's commits: none the host landed, and none a merge of a default branch brought.
fn messages(
    repo: &Repository,
    (from, to, fork): (&ViewCommit, &ViewCommit, &ViewCommit),
) -> Result<Vec<CommitMessage>, crate::Error> {
    let (from, to, fork) = (
        repo.laid(from)?.code,
        repo.laid(to)?.code,
        repo.laid(fork)?.code,
    );
    let mut messages = Vec::new();
    for logged in repo.commits(Some(&from), &to)? {
        if logged.message.cause::<LandReason>().is_some()
            || repo.is_ancestor(&logged.commit, &fork)?
        {
            continue;
        }
        messages.push(logged.message);
    }
    Ok(messages)
}

/// The open rows at the range's end `now` a reviewer reads: every row for a `whole` review, else those the rows show a range that changes from `was`.
fn rows_reached(
    engine: &Engine,
    (was, now): (&Snapshot<'_>, &Snapshot<'_>),
    whole: bool,
) -> Result<Vec<Row>, crate::Error> {
    let rows = Rows::at(now).map_err(fair_carry::CarryError::from)?.rows;
    if whole {
        return Ok(rows.iter().cloned().collect());
    }
    let design = now.design()?;
    let paths = now.since(was)?;
    let changed = design.changed_nodes(was.design()?);
    Ok(rows
        .for_range(&paths, &changed, &engine.row_kinds())
        .into_iter()
        .cloned()
        .collect())
}

/// A reviewer's finding on the review it runs, `review`: a row it opens, or a close of an open row it may close, read against the tip it reviews.
pub(super) fn reviewer_finding(
    host: &Host,
    review: &Review,
    call: &calls::Finding,
) -> Result<(), Error> {
    let id = review.id;
    let taken = read_review(host, &review.tip(), call.report.clone())?;
    host.on_owner(move |owner, promise| {
        let moved = owner.state.carrying.mover().review_found(id, taken);
        promise.keep(match moved {
            Ok(next) => {
                let _ = owner.go(next);
                Ok(())
            }
            Err(refused) => Err(crate::Error::from(CallRefused::Review(refused))),
        });
    })
}

/// A reviewer's end: the rows it closes, read against the tip it reviews, and what is wrong at each mismatch it was asked about, whose files a unit writes; then it retires.
pub(super) fn reviewed(host: &Host, caller: &Caller, call: calls::Reviewed) -> Result<(), Error> {
    let worker = host.member_of(caller).worker()?;
    let review = reviewing(host, &worker).ok_or(Error::from(CallRefused::NotReviewer))?;
    let id = review.id;
    if host.shared.now().carrying.slot().paused() {
        return Err(Error::from(CallRefused::ReviewPaused));
    }
    let mut closes = Vec::new();
    if !call.end.closes.is_empty() {
        let job = &host.shared.job;
        let repo = &job.repo;
        let head = repo.head().map_err(crate::Error::from)?;
        let open = Rows::at(&repo.at(&head).map_err(crate::Error::from)?)
            .map_err(|err| crate::Error::from(fair_carry::CarryError::from(err)))?
            .rows;
        for (key, reason) in call.end.closes {
            let entry = (job.engine.reviewed_close(&open, key, reason))
                .map_err(|why| Error::from(CallRefused::Report(why)))?;
            closes.push(entry);
        }
    }
    let mismatches = call.end.mismatches;
    if !mismatches.is_empty() {
        let job = &host.shared.job;
        let unwritten = (host.shared.now().carrying)
            .unwritten(&job.engine, &job.repo, mismatches.values())
            .map_err(crate::Error::from)?;
        if let Some(why) = unwritten {
            return Err(Error::from(CallRefused::Unscoped(why)));
        }
    }
    host.on_owner(move |owner, promise| {
        let ended = owner.review_ended(id, Some(ReviewEnd { closes, mismatches }));
        promise.keep(ended.map_err(|refused| crate::Error::from(CallRefused::Review(refused))));
    })
}

/// The review that runs, when `worker` is its reviewer.
pub(super) fn reviewing(host: &Host, worker: &super::Worker) -> Option<Review> {
    let id = worker.reviewer()?;
    host.shared.now().carrying.slot().reviews().of(id).cloned()
}

/// `report` read as a reviewer's over the tip `tip` and the open rows at HEAD; the engine's refusal crosses as it is.
fn read_review(
    host: &Host,
    tip: &fair_project::ReadCommit,
    report: Report<fair_carry::RowId>,
) -> Result<ReviewTaken, Error> {
    let job = &host.shared.job;
    let repo = &job.repo;
    let at = repo.at(tip).map_err(crate::Error::from)?;
    let head = repo.head().map_err(crate::Error::from)?;
    let open = Rows::at(&repo.at(&head).map_err(crate::Error::from)?)
        .map_err(|err| crate::Error::from(fair_carry::CarryError::from(err)))?
        .rows;
    (job.engine.reviewed(&at, &open, report))
        .map_err(crate::Error::from)?
        .map_err(|why| Error::from(CallRefused::Report(why)))
}
