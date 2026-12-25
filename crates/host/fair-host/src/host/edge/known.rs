//! Who a caller is to the host: the protocol's one lookup over the sessions
//! the crew lists, and the facts each call reads of its answer. Only this
//! module reads a caller, and what it hands out says nothing of whom the
//! caller works for: a call learns whom it speaks as, whether the host holds
//! it in a seat, and which session's task its task calls act for.

use std::path::PathBuf;

use fair_agent::{SessionId, SessionName};
use fair_base::Speaker;
use fair_carry::{Carrying, ReviewerId, SeatId};
use fair_project::ReadCommit;
use fair_protocol::{Among, CallRefused, Caller, Error, ListedSession, Returns, SessionKind};

use super::super::crew::Crew;
use super::super::{Host, Job};
use crate::ids::Who;

/// A session the crew lists, as the lookup reads it.
struct CrewSession {
    id: Option<SessionId>,
    who: Who,
    name: SessionName,
    kind: SessionKind,
}

impl ListedSession for CrewSession {
    fn launched_as(&self) -> &SessionName {
        &self.name
    }

    fn runtime_id(&self) -> Option<&SessionId> {
        self.id.as_ref()
    }

    fn kind(&self) -> SessionKind {
        self.kind
    }
}

/// Who a caller is to the host, as the protocol's lookup found it among the sessions the crew lists. Only [`Host::member_of`] makes one.
pub(super) struct Known {
    found: Among<CrewSession>,
    /// The serving session's member, whose task the task calls of a person's session act for.
    serving: Option<Worker>,
}

impl Host {
    /// Who `caller` is to this host, read once from its crew by the protocol's one lookup: the one answer every call reads.
    pub(super) fn member_of(&self, caller: &Caller) -> Known {
        let now = self.shared.now();
        let crew = &now.host.crew;
        let job = self.shared.job.hash;
        let listed = (crew.listed()).map(|(id, who, kind)| CrewSession {
            id: id.cloned(),
            who,
            name: who.name(job),
            kind,
        });
        Known {
            found: caller.among(listed),
            serving: Worker::serving(crew),
        }
    }
}

impl Known {
    /// Whom the caller speaks as in a choice, an answer or a run, and whose events its feed hears. A worker, or a launch the crew does not list, speaks for no one.
    ///
    /// # Errors
    /// When the caller speaks for no one.
    pub(super) fn speaker(&self) -> Result<Speaker, Error> {
        self.found
            .speaker()
            .ok_or(Error::from(CallRefused::WorkerSpeaks))
    }

    /// The session the host holds in a seat that the caller is.
    pub(super) fn seated(&self) -> Option<Seated> {
        let (seen, returns) = self.found.seated()?;
        Some(Seated {
            id: seen.id.clone()?,
            returns,
        })
    }

    /// The launch under way that the caller is, by whom it works for, with the id the caller gives, which its launch has not given back yet.
    pub(super) fn unbound(&self) -> Option<(Who, SessionId)> {
        let (seen, id) = self.found.unbound()?;
        Some((seen.who, id.clone()))
    }

    /// The session whose task the caller's task calls act for: the caller itself where the crew lists it, and the serving session's member for a person's session. A launch the crew does not list holds no task, and speaks for no one.
    ///
    /// # Errors
    /// When the caller is a launch under way or one the crew does not list, or the crew lists no session whose task it could act for.
    pub(super) fn worker(&self) -> Result<Worker, Error> {
        let worker = self.found.listed_or(
            |seen| seen.id.clone().map(|id| Worker { id, who: seen.who }),
            || self.found.speaker().and(self.serving.clone()),
        );
        Ok(worker.ok_or(CallRefused::NoWorker)?)
    }

    /// The session the crew lists that the caller is, once its launch gave its id: what the host measures of it waits on the caller's own calls. None for any other caller.
    pub(super) fn session(&self) -> Option<SessionId> {
        self.found.listed_or(|seen| seen.id.clone(), || None)
    }
}

/// A session the host holds in a seat, with how it hands its task back. Only a caller's [`Known`] gives one.
pub(in crate::host) struct Seated {
    id: SessionId,
    returns: Returns,
}

impl Seated {
    /// The session.
    pub(in crate::host) fn id(&self) -> &SessionId {
        &self.id
    }

    /// How it hands its task back through a base tool, which the end of its turn is owed.
    pub(in crate::host) fn returns(&self) -> Returns {
        self.returns
    }
}

/// The session whose task a call acts for, which holds whom it works for. Only this module makes one: from a caller's [`Known`], or as the serving session's member for a step.
#[derive(Clone)]
pub(super) struct Worker {
    id: SessionId,
    who: Who,
}

impl Worker {
    /// The serving session's member, which a step briefs, while the crew holds it.
    pub(super) fn serving(crew: &Crew) -> Option<Worker> {
        let (id, _) = crew.of(Who::Serving)?;
        Some(Worker {
            id: id.clone(),
            who: Who::Serving,
        })
    }

    /// The session.
    pub(super) fn id(&self) -> &SessionId {
        &self.id
    }

    /// The seat whose task its task calls act for, as `carrying` holds it now.
    ///
    /// # Errors
    /// When it acts for no seat's task now.
    pub(super) fn seat(&self, carrying: &Carrying) -> Result<SeatId, Error> {
        (self.who.seat(carrying)).ok_or(Error::from(CallRefused::Unheld))
    }

    /// Whether its task calls read the edit, as `carrying` holds it now.
    pub(super) fn reads(&self, carrying: &Carrying) -> bool {
        self.who.reads(carrying)
    }

    /// The review it is the reviewer of, if any.
    pub(super) fn reviewer(&self) -> Option<ReviewerId> {
        match self.who {
            Who::Reviewer(review) => Some(review),
            Who::Seat(_) | Who::Reader(_) | Who::Supervisor | Who::Serving => None,
        }
    }

    /// Where it works in `job`: its worktree, or the checkout.
    pub(super) fn workspace(&self, job: &Job) -> PathBuf {
        job.workspace(self.who)
    }

    /// The checkout it works in, read as `job`'s repository.
    pub(super) fn checkout(&self, job: &Job) -> Result<fair_project::Worktree, crate::Error> {
        job.checkout_of(self.who)
    }

    /// Resets the worktree the host makes for it to `input`.
    pub(super) fn reset(&self, job: &Job, input: &ReadCommit) -> Result<(), crate::Error> {
        super::super::owner::reset(job, self.who, input)
    }
}
