//! The host's error type, and the kind each error crosses the protocol as.

use fair_agent::AgentError;
use fair_base::{Fails, Failure, SaidFailure};
use fair_os::OsError;
use fair_protocol::{CallRefused, Halted, Unfound};

use crate::state::Aside;

/// Every error the host returns. Each kind is the failure of one party: the world outside the host, a worker, or the host itself. What the host says of its own failure is the protocol's type; an error of a crate below it keeps its own type.
#[derive(Debug)]
pub struct Error(pub(crate) HostError);

/// Why a host call failed. Only this crate makes these cases; callers read the error through [`Display`](std::fmt::Display), [`Fails`], or [`fair_protocol::Error::from`].
#[derive(Debug)]
pub(crate) enum HostError {
    /// A file of a revision does not read, a code file a tie names among them.
    Unreadable(fair_base::Unreadable),
    /// The repository refused or failed.
    Project(fair_project::ProjectError),
    /// The carry engine refused or failed.
    Carry(fair_carry::CarryError),
    /// The checks refused a check or failed to read its tree.
    Check(fair_run::RunError),
    /// The agent runtime refused.
    Agent(AgentError),
    /// A program the host runs did not start, or a file of the host's was not written whole.
    Os(OsError),
    /// A host's own protocol error, or an error returned by a host another process serves.
    Protocol(fair_protocol::Error),
}

/// Why a saved state is not to be had whole at this build.
#[derive(Clone, Debug)]
pub(crate) enum StateUnread {
    /// A line names another version than this build reads, or none.
    Version {
        /// The version the line names.
        found: Option<u32>,
        /// The version this build reads.
        expected: u32,
    },
    /// A line does not read, in serde's words.
    Line(String),
    /// The file cannot be read as lines.
    File(SaidFailure<fair_lang::FindingCites>),
    /// The file reads, and the engine cannot make its state again over the repository.
    Restore(SaidFailure<fair_lang::FindingCites>),
}

fair_base::words!(StateUnread: fair_lang::FindingCites {
    StateUnread::Version { found: Some(found), expected } => [
        "its version is ", text(found), " and this build reads version ", text(expected),
    ],
    StateUnread::Version { found: None, expected } => [
        "it names no version and this build reads version ", text(expected),
    ],
    StateUnread::Line(why) => ["a line does not read: ", text(why)],
    StateUnread::File(why) => [then(why)],
    StateUnread::Restore(why) => ["it does not restore over this repository: ", then(why)],
});

/// The host set its saved state file and its event log aside, since one of them did not read whole at this build, and started fresh from git and the files it keeps.
#[derive(Debug)]
pub(crate) struct StateAside {
    /// The names the two files went under, in the runtime folder.
    pub(crate) pair: Aside,
    /// Why one did not read.
    pub(crate) why: StateUnread,
}

fair_base::error!(StateAside: fair_lang::FindingCites {
    StateAside { pair, why } => [
        "the job's saved state or its event log did not read (",
        then(why),
        "), so the host set them aside as ",
        text(pair.state().name()),
        " and ",
        text(pair.events().name()),
        " in its runtime folder and started from git and .fair/. Its pause, open decisions and past events went with them, and the sessions it recorded were retired",
    ],
});

impl Fails for StateAside {
    fn failure(&self) -> Failure {
        Failure::BROKEN
    }
}

/// The job supervisor ended repeated turns without resolving open events that wait on it.
#[derive(Debug)]
pub(crate) struct SupervisorUnresolved {
    /// The open event ids left unresolved.
    pub(crate) events: Vec<fair_protocol::EventId>,
    /// How many consecutive turn-end holds the supervisor ignored.
    pub(crate) holds: u8,
}

fair_base::error!(SupervisorUnresolved: fair_lang::FindingCites {
    SupervisorUnresolved { events, holds } => [
        "the job supervisor did not resolve open events (",
        each(events, ", ", |id| [text(id)]),
        ") after ",
        text(holds),
        " turn-end holds",
    ],
});

impl Fails for SupervisorUnresolved {
    fn failure(&self) -> Failure {
        Failure::BROKEN
    }
}

/// A piece of the host's slow work panicked.
#[derive(Debug)]
pub(crate) struct WorkPanicked(String);

impl WorkPanicked {
    /// The panic whose payload is `panic`, in its own words where it has any.
    pub(crate) fn of(panic: &(dyn std::any::Any + Send)) -> WorkPanicked {
        let words = (panic.downcast_ref::<String>().map(String::as_str))
            .or_else(|| panic.downcast_ref::<&str>().copied());
        WorkPanicked(words.unwrap_or("no words").to_owned())
    }
}

fair_base::error!(WorkPanicked: fair_lang::FindingCites {
    WorkPanicked(words) => [
        "the host's own work panicked (",
        text(words),
        "), so the host ended; start it again to go on from the job's saved state",
    ],
});

impl Fails for WorkPanicked {
    fn failure(&self) -> Failure {
        Failure::BROKEN
    }
}

/// The job owes work, as where it stands says, while nothing runs and no event waits on a person.
#[derive(Debug)]
pub(crate) struct JobIdle {
    /// Where the job stands.
    pub(crate) stands: fair_carry::JobStands,
}

fair_base::error!(JobIdle: fair_lang::FindingCites {
    JobIdle { stands } => [
        "the job stands ",
        then(stands),
        " while nothing runs and no event waits on a person: resume the job to read and check it again",
    ],
});

impl Fails for JobIdle {
    fn failure(&self) -> Failure {
        Failure::BROKEN
    }
}

// The host's words are the words of the protocol's crossing of the error.
fair_base::error!(Error(HostError): fair_lang::FindingCites {
    HostError::Protocol(err) => [source(err)],
    HostError::Unreadable(err) => [source(err)],
    HostError::Project(err) => [source(err)],
    HostError::Carry(err) => [source(err)],
    HostError::Check(err) => [source(err)],
    HostError::Agent(err) => [source(err)],
    HostError::Os(err) => [source(err)],
});

impl Fails for Error {
    fn failure(&self) -> Failure {
        self.kind()
    }
}

impl Error {
    /// The kind this error crosses the protocol as: whose failure it is.
    pub(crate) fn kind(&self) -> Failure {
        match &self.0 {
            HostError::Os(err) => err.failure(),
            HostError::Project(err) => err.failure(),
            HostError::Unreadable(err) => err.failure(),
            HostError::Check(err) => err.failure(),
            HostError::Carry(err) => err.failure(),
            HostError::Agent(err) => err.failure(),
            HostError::Protocol(err) => err.failure(),
        }
    }
}

/// An error names no git object a hold keeps.
impl<P> fair_base::Parts<P> for Error {
    fn parts(&self, _: &mut dyn FnMut(P)) {}
}

/// A host's error crosses the protocol as the kind of its failure, with its words.
impl From<Error> for fair_protocol::Error {
    fn from(err: Error) -> fair_protocol::Error {
        use fair_protocol::Error as Crossed;
        match err.0 {
            HostError::Protocol(err) => err,
            HostError::Os(err) => Crossed::failed(&err),
            HostError::Unreadable(err) => Crossed::failed(&err),
            HostError::Project(err) => Crossed::failed(&err),
            HostError::Carry(err) => Crossed::failed(&err),
            HostError::Check(err) => Crossed::failed(&err),
            HostError::Agent(err) => Crossed::failed(&err),
        }
    }
}

impl From<fair_base::Unreadable> for Error {
    fn from(err: fair_base::Unreadable) -> Error {
        Error(HostError::Unreadable(err))
    }
}

/// The checkout's refusal is the host's: what was asked is not allowed in the checkout's state, in the repository's words, with the call made again once a person acts on it.
impl From<fair_project::ProjectError> for Error {
    fn from(err: fair_project::ProjectError) -> Error {
        if err.failure() == Failure::REFUSED {
            Error::from(CallRefused::Checkout {
                said: SaidFailure::of(&err),
                again: err.again(),
            })
        } else {
            Error(HostError::Project(err))
        }
    }
}

impl From<fair_carry::CarryError> for Error {
    fn from(err: fair_carry::CarryError) -> Error {
        Error(HostError::Carry(err))
    }
}

impl From<fair_run::RunError> for Error {
    fn from(err: fair_run::RunError) -> Error {
        Error(HostError::Check(err))
    }
}

impl From<AgentError> for Error {
    fn from(err: AgentError) -> Error {
        Error(HostError::Agent(err))
    }
}

impl From<OsError> for Error {
    fn from(err: OsError) -> Error {
        Error(HostError::Os(err))
    }
}

impl From<fair_protocol::Error> for Error {
    fn from(err: fair_protocol::Error) -> Error {
        Error(HostError::Protocol(err))
    }
}

impl From<CallRefused> for Error {
    fn from(refusal: CallRefused) -> Error {
        Error(HostError::Protocol(refusal.into()))
    }
}

impl From<Unfound> for Error {
    fn from(what: Unfound) -> Error {
        Error(HostError::Protocol(what.into()))
    }
}

impl From<Halted> for Error {
    fn from(why: Halted) -> Error {
        Error(HostError::Protocol(why.into()))
    }
}
