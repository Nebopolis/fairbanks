//! Why a runtime refuses, by the kind of failure a caller acts on, and its
//! words.

use fair_base::{Failure, Is};
use fair_os::OsError;

use crate::{SessionId, SessionName};

/// A runtime's own reason in its own words, by the runtime's crate, which a caller shows and does not take apart.
pub(crate) type RuntimeReason = fair_base::CrateWords;

#[derive(Debug, Is)]
#[is(on = AgentError, no_eq)]
pub(crate) enum Refusal {
    /// No session has the id.
    #[is(built)]
    NotFound(SessionId),
    /// What a caller gave does not read as the runtime's.
    #[is(built)]
    Invalid(Invalid),
    /// The runtime is not set up on this machine or in this process: a variable or a file it needs is missing or does not read.
    #[is(built)]
    Setup(RuntimeReason),
    /// A program of the runtime did not start, or a file of it was not written.
    #[is(built(from))]
    Os(OsError),
    /// A program of the runtime ran and did not do what it was asked: the program, how it ended and what it printed.
    #[is(built)]
    Ran(RuntimeReason),
    /// A launch's session may run, and the runtime did not learn its id, so the caller finds it by its name.
    #[is(built)]
    Unrecorded {
        /// The session's launch name.
        name: SessionName,
        /// Why its id is unknown, as the runtime's own step says.
        why: RuntimeReason,
    },
    /// A step of the runtime's own failed.
    #[is(built)]
    Runtime(RuntimeReason),
}

/// Why a runtime refuses, one kind to each failure a caller acts on, which its [`fair_base::Fails`] impl gives. A caller's own failures stay the caller's, and a runtime's own steps travel in the runtime's words.
#[derive(Debug)]
pub struct AgentError(pub(crate) Refusal);

impl AgentError {
    /// Whether the launch may have started a session whose id the runtime did not learn, so a caller finds it by launch name.
    #[must_use]
    pub fn is_unrecorded(&self) -> bool {
        matches!(self.0, Refusal::Unrecorded { .. })
    }
}

/// An unknown session is not found, what does not read is invalid, a runtime not set up is the machine's settings, fair-os's failure is its own, and a program or step that ran and failed is a process's.
impl fair_base::Fails for AgentError {
    fn failure(&self) -> Failure {
        match &self.0 {
            Refusal::NotFound(_) => Failure::NOT_FOUND,
            Refusal::Invalid(_) => Failure::INVALID,
            Refusal::Setup(_) => Failure::CONFIG,
            Refusal::Os(err) => err.failure(),
            Refusal::Ran(_) | Refusal::Unrecorded { .. } | Refusal::Runtime(_) => Failure::PROCESS,
        }
    }
}

/// What a caller gave a runtime that does not read as the runtime's.
#[derive(Debug)]
pub enum Invalid {
    /// A hook's name or input the runtime does not read, in its words.
    Hook(RuntimeReason),
}

// What failed, in the runtime's own words.
fair_base::error!(AgentError(Refusal): fair_base::Cited {
    Refusal::NotFound(id) => ["no session has the id ", text(id)],
    Refusal::Invalid(given) => [then(given)],
    Refusal::Setup(why) => ["the runtime is not set up: ", then(why)],
    Refusal::Os(err) => [source(err)],
    Refusal::Ran(why) | Refusal::Runtime(why) => [then(why)],
    Refusal::Unrecorded { name, why } => [text(name), " may run, and its id is unknown: ", then(why)],
});

// The runtime's words of what does not read.
fair_base::words!(Invalid: fair_base::Cited {
    Invalid::Hook(why) => [then(why)],
});
