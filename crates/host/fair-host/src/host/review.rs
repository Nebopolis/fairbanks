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
    if let Some(then) = then {
        then(owner, asked);
    }
}

impl Owner {
    /// Launches the reviewer session when the engine opens `review` inside its room; in external mode, opens a reviewer slot awaiting `bind`.
    pub(super) fn open_reviewer(&mut self, review: &Review) {
        let who = Who::Reviewer(review.id);
        if self.state.host.crew.of(who).is_some() {
            return;
        }
        if self.job.mode.is_external() {
            if self.state.host.crew.open_slot_get(who).is_none() {
                self.state.host.crew.open_slot(
                    who,
                    super::crew::OpenSlotState {
                        model: fair_carry::Model::of(None, None),
                        omit_project_instructions: false,
                        kept: false,
                    },
                );
            }
            if let Some((asked, then)) = self.review_hears.take() {
                if asked == review.id
                    && let Some(slot) = who.slot_id()
                {
                    let opened = Reviewing::Open {
                        slot,
                        from: review.from(),
                        to: review.tip().clone(),
                    };
                    then(self, Ok(opened));
                } else {
                    self.review_hears = Some((asked, then));
                }
            }
            return;
        }
        let launch = Launched {
            who,
            tools: edge::worker_tools(who),
            reads: None,
            model: None,
            input: Some(review.tip().clone()),
            omit_project_instructions: false,
        };
        self.launch(launch, None);
    }

    /// Asks a review of `range`; `then` hears what it came to once a reviewer launched, or at once.
    pub(super) fn review(&mut self, range: &Range, then: Option<ReviewHearer>) {
        let reviews = self.state.carrying.slot().reviews();
        if let Some(running) = reviews.running() {
            let to = running.tip().clone();
            let who = Who::Reviewer(running.id);
            let asked = match self.state.host.crew.of(who) {
                Some((id, _)) => Reviewing::Running {
                    reviewer: id.clone(),
                    to,
                },
                None if self.state.host.crew.open_slot_get(who).is_some() => Reviewing::Open {
                    slot: fair_protocol::SlotId::Reviewer(running.id),
                    from: running.from(),
                    to,
                },
                None => Reviewing::Read { to },
            };
            answer(self, then, Ok(asked));
            return;
        }
        if let Some(waiting) = reviews.waiting() {
            let to = waiting.tip().clone();
            answer(self, then, Ok(Reviewing::Read { to }));
            return;
        }
        let slot = self.state.carrying.slot();
        let target = match &range.to {
            Some(to) => Some(ReviewTarget::chosen(to.clone())),
            None => ReviewTarget::now(&slot),
        };
        let Some(target) = target else {
            let refused = Error::from(fair_protocol::CallRefused::NoTip);
            answer(self, then, Err(refused));
            return;
        };
        let reviews = slot.reviews();
        let to = target.files();
        if range.start.next() && reviews.read(&target) {
            answer(self, then, Ok(Reviewing::Read { to }));
            return;
        }
        let start = range.start.clone();
        let reviews = reviews.clone();
        let job = Arc::clone(&self.job);
        self.lane(Lane::Sessions, None, move || {
            let asked = (reviews.ask(&job.repo, target, &start, now())).map_err(Error::from);
            Box::new(move |owner: &mut Owner| match asked {
                Ok(ReviewAsked::Launch(ask)) => {
                    let (id, move_next) = owner.state.carrying.mover().begin_review(ask);
                    if let Some(id) = id {
                        owner.review_hears = then.map(|then| (id, then));
                        let _ = owner.go(move_next);
                    } else {
                        answer(owner, then, Ok(Reviewing::Read { to }));
                    }
                }
                Ok(ReviewAsked::Read(ask)) => {
                    owner.moved(|mover| mover.review_read(&ask));
                    answer(owner, then, Ok(Reviewing::Read { to }));
                }
                Ok(ReviewAsked::Unforked) => {
                    let refused = Error::from(fair_protocol::CallRefused::Unforked);
                    answer(owner, then, Err(refused));
                }
                Err(err) => answer(owner, then, Err(err)),
            })
        });
    }

    /// The reviewer `review` launched as `id`, or did not: whoever asked for its review hears it.
    pub(super) fn reviewer_launched(&mut self, review: ReviewerId, id: Option<&SessionId>) {
        let Some((asked, then)) = self.review_hears.take() else {
            return;
        };
        if asked != review {
            self.review_hears = Some((asked, then));
            return;
        }
        let running = self.state.carrying.slot().reviews().of(review).cloned();
        if let (Some(id), Some(review)) = (id, running) {
            let asked = Reviewing::Launched {
                reviewer: id.clone(),
                from: review.from().clone(),
                to: review.tip().clone(),
            };
            then(self, Ok(asked));
        } else {
            then(self, Err(Error::from(fair_protocol::Halted::Unlaunched)));
        }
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
        let ended = self.state.carrying.mover().review_ended(review, end);
        if matches!(&ended, Ok(_) | Err(ReviewRefused::Ended)) {
            let who = Who::Reviewer(review);
            if let Some(id) = (self.state.host.crew.of(who)).map(|(id, _)| id.clone()) {
                self.state.host.crew.remove(&id);
                self.retire(id, who);
            }
        }
        let _ = self.go(ended?);
        Ok(())
    }

    /// Reads the reviewers that run as `observed` lists them: one gone, failed, stopped or among the `hung` ends its review unfinished.
    pub(super) fn reviewer_seen(&mut self, observed: &[Observed], hung: &[SessionId]) {
        let gone: Vec<ReviewerId> = (self.state.host.crew.iter())
            .filter_map(|(id, member)| match member.who {
                Who::Reviewer(review) => Some((id, review)),
                Who::Seat(_) | Who::Reader(_) | Who::Supervisor | Who::Serving => None,
            })
            .filter(|(id, _)| !super::oversee::runs(observed, hung, id))
            .map(|(_, review)| review)
            .collect();
        for review in gone {
            let _ = self.review_ended(review, None);
        }
    }
}

/// The seconds since the Unix epoch.
pub(super) fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}
