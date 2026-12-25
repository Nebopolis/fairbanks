//! The agent driver: the contract a caller drives an agent runtime by, the
//! runtime of a caller whose serving session does its tasks, and with the
//! `fake` feature a runtime for a caller's tests. Each thing a runtime
//! carries travels one way. A line for a session goes on the caller's feed,
//! which the session hears between turns, and [`Backend::wake`] only makes
//! sure the session runs to hear it. A turn's end and a session's start,
//! resume and end reach the caller as the [`Hooked`] report the runtime
//! reads from its hook through [`SessionSide::report`], and the caller's
//! [`HookAnswer`] goes back through [`SessionSide::answered`]. Where each
//! session works is the runtime's [`Sessions`]: [`Sessions::place`]
//! answers for a session's name and access with a [`Workplace`], a
//! [`RuntimeWorktree`] the runtime makes or a checkout the caller makes or
//! has. Only a [`Launcher`] starts sessions, and a runtime makes one only
//! where it can connect each session to the caller's tool server, which
//! [`Launch::tools`] names the tools of. A caller takes a [`Launch`]'s
//! [`Placing`] from the launcher's `placing`, which places it by that
//! launcher's own answer, makes that place ready, and starts it in the
//! directory it gives for the place, which hands the launcher the
//! [`PlacedLaunch`] with its [`Workdir`]. Nothing else makes a
//! `PlacedLaunch`, so each session starts where its own runtime places it. A
//! session is who the id its runtime gave at launch says, which the runtime
//! hands the session's processes ([`SessionSide::session`]), and every
//! process of a launched session holds its launch name from its first
//! ([`SessionSide::name`]), so a launched session is never taken for one no
//! caller launched. A runtime keeps its own facts: where its worktrees lie,
//! the directories it marked for its launches, and how it holds a session to
//! its [`Access`]. Its refusals are [`AgentError`]'s kinds, with its own
//! steps as their source. It knows no fairbanks type and runs no git.

#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]
#![forbid(unsafe_code)]
#![deny(dead_code, unreachable_pub, unnameable_types)]

/// Environment-based worker identity for externally orchestrated sessions.
mod env;
/// Why a runtime refuses, and its words.
mod error;
/// The backend for a host driven by an external orchestrator.
mod external;
#[cfg(feature = "fake")]
/// A runtime for a caller's tests.
mod fake;
/// What a runtime's hook reports and the caller's answer.
mod hook;
/// A session's id and name.
mod ids;
/// What a caller asks a runtime to start, and what a session may do.
mod launch;
/// What a runtime sees of its sessions.
mod observe;
/// The traits a runtime implements.
mod runtime;
/// The runtime whose one session is the caller's serving session.
mod serving;
/// Where a launched session works, who makes its checkout, and the start of its launch.
mod sessions;
/// A session's state as its runtime sees it.
mod state;

pub use env::{EnvSessionSide, SESSION_ID_ENV, SESSION_NAME_ENV};
pub use error::{AgentError, Invalid};
pub use external::ExternalBackend;
#[cfg(feature = "fake")]
pub use fake::{Fake, FakeSession};
pub use hook::{Answered, Hook, HookAnswer, Hooked, PluginHook};
pub use ids::{SessionId, SessionName};
pub use launch::{Access, GitAllowed, GitRead, Launch, McpTool};
pub use observe::{Limit, Location, Observed, Usage};
pub use runtime::{Backend, Backends, Launcher, SessionSide};
pub use serving::ServingBackend;
pub use sessions::Placing;
pub use sessions::RuntimeWorktree;
pub use sessions::{PlacedLaunch, Sessions, Workdir, Workplace, Worktrees};
pub use state::SessionState;
