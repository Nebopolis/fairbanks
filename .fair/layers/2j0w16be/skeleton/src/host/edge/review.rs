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
    todo!()
}

/// What `tried` would open, import and change over HEAD, with nothing written: the design check's findings HEAD lacks, the outputs the running change writes that it changes, what an import would adopt, the carried outputs it changes and how the code it changes departs from the design's copy.
fn dry_run(shared: &Shared, tried: Tried) -> Result<DryRun, Error> {
    todo!()
}

/// The dry run of `tree` over HEAD's files `at`.
fn dry_run_over(
    shared: &Shared,
    engine: &Engine,
    (at, tree): (&Snapshot<'_>, &Snapshot<'_>),
) -> Result<DryRun, crate::Error> {
    todo!()
}

/// The brief of the running review `review`: its range, changed files, commit messages, decision log, open rows it reaches, rules waiting on review, and design view.
pub(super) fn review_brief(host: &Host, review: &Review) -> Result<Brief, Error> {
    todo!()
}

/// The decision log and settle events a reviewer reads.
fn decision_events(events: &Events) -> Vec<Event> {
    todo!()
}

/// The original messages of the range's commits: none the host landed, and none a merge of a default branch brought.
fn messages(
    repo: &Repository,
    (from, to, fork): (&ViewCommit, &ViewCommit, &ViewCommit),
) -> Result<Vec<CommitMessage>, crate::Error> {
    todo!()
}

/// The open rows at the range's end `now` a reviewer reads: every row for a `whole` review, else those the rows show a range that changes from `was`.
fn rows_reached(
    engine: &Engine,
    (was, now): (&Snapshot<'_>, &Snapshot<'_>),
    whole: bool,
) -> Result<Vec<Row>, crate::Error> {
    todo!()
}

/// A reviewer's finding on the review it runs, `review`: a row it opens, or a close of an open row it may close, read against the tip it reviews.
pub(super) fn reviewer_finding(
    host: &Host,
    review: &Review,
    call: &calls::Finding,
) -> Result<(), Error> {
    todo!()
}

/// A reviewer's end: the rows it closes, read against the tip it reviews; then it retires.
pub(super) fn reviewed(host: &Host, caller: &Caller, call: calls::Reviewed) -> Result<(), Error> {
    todo!()
}

/// The review that runs, when `worker` is its reviewer.
pub(super) fn reviewing(host: &Host, worker: &super::Worker) -> Option<Review> {
    todo!()
}

/// `report` read as a reviewer's over the tip `tip` and the open rows at HEAD; the engine's refusal crosses as it is.
fn read_review(
    host: &Host,
    tip: &fair_project::ReadCommit,
    report: Report<fair_carry::RowId>,
) -> Result<ReviewTaken, Error> {
    todo!()
}
