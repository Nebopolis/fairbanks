//! The protocol between a fairbanks host and the sessions and commands
//! that reach it, owned here and imported whole: the calls a host answers,
//! [`Service`], over the owners' types. Each action a session may take is
//! one call type in [`calls`], which states its name, the roles that may
//! call it and its reply on its [`calls::Call`] impl: the one list of actions.
//! A call's arguments and reply are the owner's types wherever a crate below
//! owns the concept: the engine's decisions, facts, tells and refusals, the
//! project's statements and ids, the checks' results. The protocol's own
//! types are only the host's concepts no crate below owns: the event log and
//! feed ([`events`]), what the host shows of its crew, check queue, reviews
//! and in-session driving ([`views`]), what a person states of a run or a
//! review ([`statements`]), who a caller is, and a machine's jobs and their
//! records. Every type that crosses implements [`Crosses`], implemented here
//! for each in one list beside [`prelude`], which re-exports the owners'
//! types the protocol carries: the protocol is defined in one place. An
//! owner's type read off the wire deserializes only through its own checked
//! parse; whether it holds now is the owner's check when it applies it.

#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]
#![deny(dead_code, unreachable_pub, unnameable_types)]

pub mod calls;
/// What a call fails with, and whose failure each kind is.
mod error;
pub mod events;
#[cfg(feature = "fake")]
/// A scripted service for a caller's tests.
mod fake;
/// The host side the plugin starts and parks jobs through.
mod hosts;
/// The id of an event, the protocol's own.
mod ids;
/// How a job's host is started.
mod mode;
/// The calls a host answers.
mod service;
/// The host socket, its client and its server.
mod socket;
pub mod statements;
pub mod views;
/// Who a caller is, the roles it holds, and a machine's jobs with no host.
mod who;

pub use error::{CallRefused, Error, Halted, Unfound, Unread};
pub use fair_carry::Active;
#[cfg(feature = "fake")]
pub use fake::FakeService;
pub use hosts::{HostSide, Hostless, HostlessTurn, Hosts, StartAsk, StartedHost};
pub use ids::{EventId, ShowOf, SlotId};
pub use mode::HostMode;
pub use service::Service;
pub use socket::{
    HOLDS_WAIT, HostClient, HostLock, HostSocket, PLUGIN_PROTOCOL_ENV, PROTOCOL_VERSION,
    check_plugin_protocol, host_socket_env, plugin_launcher,
};
pub use who::{
    Among, Caller, Home, HostedModes, JobSession, JobStanding, ListedSession, OnDisk, Returns,
    Role, Roles, SeatAnswer, SessionFile, SessionKind, UserDir,
};

/// A type that crosses the protocol as a row of its lists: its saved form is its serde, read only through its owner's checked parse, and the MCP edge renders it through its owner's text. Only this crate implements it: for the calls in [`calls`]' one listing, and for each reply and owner's type in the list beside [`prelude`]. A type nested inside a carried one crosses by its own serde, with a row only when the protocol names it.
pub trait Crosses:
    serde::Serialize + serde::de::DeserializeOwned + std::fmt::Debug + seal::Sealed
{
}

/// The seal of [`Crosses`], in a module no other crate reaches.
#[expect(unnameable_types, reason = "the seal of the carried types")]
mod seal {
    /// Only this crate's listings make a type carried.
    pub trait Sealed {}
}

/// The owners' types the protocol's calls, replies, events and views name, re-exported in [`prelude`], and the protocol's own replies, each made [`Crosses`], from one list. The compiler holds that every reply is a row, since a reply's value must be carried; that every owner's type the protocol names is a row is read, not compiled. The calls themselves are made carried by their own listing.
macro_rules! carried {
    (owners: $($owner:path),* $(,)?; own: $($own:path),* $(,)?) => {
        /// The owners' types the protocol names, one list: the one path a session crate names them by.
        pub mod prelude {
            $(pub use $owner;)*
        }
        $(
            impl seal::Sealed for $owner {}
            impl Crosses for $owner {}
        )*
        $(
            impl seal::Sealed for $own {}
            impl Crosses for $own {}
        )*
    };
}

carried! {
    owners:
        fair_carry::ChangeDetails,
        fair_carry::ChangeId,
        fair_carry::ChangeStatus,
        fair_carry::Decided,
        fair_carry::Decision,
        fair_carry::DecisionKind,
        fair_carry::Departing,
        fair_carry::FindingNumber,
        fair_carry::HandBack,
        fair_carry::Heed,
        fair_carry::JobStands,
        fair_carry::Model,
        fair_carry::RefusedReading,
        fair_carry::ReportOutcome,
        fair_carry::ReportedFinding,
        fair_carry::ReviewerId,
        fair_carry::Row,
        fair_carry::RowCounts,
        fair_carry::RowId,
        fair_carry::RowsPage,
        fair_carry::Said,
        fair_carry::SeatId,
        fair_carry::SlotStatus,
        fair_carry::StateFound,
        fair_carry::TaskEnded,
        fair_carry::TaskId,
        fair_carry::Tell,
        fair_carry::TileKey,
        fair_carry::Verdict,
        fair_lang::FindingWords,
        fair_lang::LayerName,
        fair_lang::NodeAt,
        fair_project::CommitMessage,
        fair_project::DesignAtFinish,
        fair_project::DesignFinished,
        fair_project::NamedLine,
        fair_project::OnLine,
        fair_project::ReadCommit,
        fair_project::Rev,
        fair_project::Stat,
        fair_project::Submitted,
        fair_project::ToolCall,
        fair_project::ViewCommit,
        fair_run::CheckId,
        fair_run::CheckResult,
        fair_run::CheckStatus,
        fair_run::RunNumber;
    own:
        String,
        events::Event,
        events::FeedItem,
        events::Told,
        views::HostStatus,
        views::Details,
        views::Ran,
        views::CheckReply,
        views::StepReply,
        views::PollReply,
        views::BoundReply,
        views::Finished,
        views::ReviewReply,
        views::Brief,
        Returns,
        views::JobsInReach,
        Error,
        EventId,
        SlotId,
        Role,
}

/// A carried reply that holds nothing.
impl seal::Sealed for () {}
impl Crosses for () {}

/// A carried yes or no.
impl seal::Sealed for bool {}
impl Crosses for bool {}

/// A carried list.
impl<T: Crosses> seal::Sealed for Vec<T> {}
impl<T: Crosses> Crosses for Vec<T> {}

/// A carried value or none.
impl<T: Crosses> seal::Sealed for Option<T> {}
impl<T: Crosses> Crosses for Option<T> {}
