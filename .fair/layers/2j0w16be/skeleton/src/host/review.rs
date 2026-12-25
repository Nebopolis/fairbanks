//! The job's reviews. A reviewer reads a range of the job's work in a
//! checkout of its own, and reads its range and inputs through `brief`.
//! A review runs only when a caller asks for a range through `review`, and
//! the engine schedules it inside its room; one runs at a time. A review of the running change reads its accepted
//! results on its parent and closes nothing. A reviewer's end, or its loss,
//! retires it with its checkout. So does its stall with the review unfinished,
//! hung, idle, blocked or stopped twice, which an event says.

use std::sync::Arc;

use fair_agent::{Observed, SessionId};
pub(crate) use fair_carry::ReviewRun as Review;
use fair_carry::{ReviewAsked, ReviewEnd, ReviewRefused, ReviewStart, ReviewTarget, ReviewerId};
use fair_project::ViewCommit;
use fair_protocol::views::Reviewing;

use super::edge;
use super::lanes::Lane;
use super::owner::{Launched, Owner, Then};
use crate::Error;
use crate::ids::Who;

/// The range a review reads.
#[derive(Clone, Debug)]
pub(crate) struct Range {
    /// Where it starts.
    pub(crate) start: ReviewStart,
    /// The view it reads up to, or the job's work now.
    pub(crate) to: Option<ViewCommit>,
}

/// Who hears what a review asked for came to, once its reviewer launched.
pub(super) type ReviewHearer = Then<Result<Reviewing, Error>>;

/// Hears `asked`, when a caller waits.
fn answer(owner: &mut Owner, then: Option<ReviewHearer>, asked: Result<Reviewing, Error>) {
    todo!()
}

impl Owner {
    /// Launches the reviewer session when the engine opens `review` inside its room; in external mode, opens a reviewer slot awaiting `bind`.
    pub(super) fn open_reviewer(&mut self, review: &Review) {
        todo!()
    }

    /// Asks a review of `range`; `then` hears what it came to once a reviewer launched, or at once.
    pub(super) fn review(&mut self, range: &Range, then: Option<ReviewHearer>) {
        todo!()
    }

    /// The reviewer `review` launched as `id`, or did not: whoever asked for its review hears it.
    pub(super) fn reviewer_launched(&mut self, review: ReviewerId, id: Option<&SessionId>) {
        todo!()
    }

    /// The review `review` ended with `end`, or unfinished as none, as the engine takes it; then its reviewer retires with its checkout, whether the engine took the end or knows no such review any more.
    ///
    /// # Errors
    /// The engine refuses the end; its reviewer stays unless that review ended.
    pub(super) fn review_ended(
        &mut self,
        review: ReviewerId,
        end: Option<ReviewEnd>,
    ) -> Result<(), ReviewRefused> {
        todo!()
    }

    /// Reads the reviewers that run as `observed` lists them: one gone, failed, stopped or among the `hung` ends its review unfinished.
    pub(super) fn reviewer_seen(&mut self, observed: &[Observed], hung: &[SessionId]) {
        todo!()
    }
}

/// The seconds since the Unix epoch.
pub(super) fn now() -> u64 {
    todo!()
}
