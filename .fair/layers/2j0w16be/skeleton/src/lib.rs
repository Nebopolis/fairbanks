//! The fairbanks host: a shell around the carry engine. It keeps what
//! is live, the watcher of HEAD, the agent sessions bound to the engine's
//! seats, the check pool, the socket, the event log and a person's choices,
//! and no machine of its own: each input becomes one engine move, and the
//! engine's answer says what the host does next. It reports each worker's
//! usage. It answers `fair-protocol`'s calls as `Host`, turning each
//! statement into the engine's input and each engine read into a protocol
//! view at one edge, and gives the plugin the host side of the machine as
//! [`Jobs`], with the commands that reach a job with or without its host and
//! the design tool over `fair-project`'s one op list. `check` runs checks
//! through `fair-run`'s queue and design check. It names only the
//! public crates of the workspaces below it, and no runtime: the binary hands
//! it one.

#![deny(dead_code, unreachable_pub, unnameable_types)]

/// What a person reads of a job with no host, as the binary prints it.
mod documents;
/// The host's error, and the kind each crosses the protocol as.
mod error;
/// The job's event log and the feeds that carry it.
mod events;
/// The host: the one entry point, its owner, its edge and its lanes.
mod host;
/// The name of each session the host launches.
mod ids;
/// The jobs of this machine, and a job's host started in process.
mod jobs;
/// The workers and refs of jobs no checkout has.
mod leftovers;
/// What the host opens a repository or a design folder with.
mod opening;
/// Parking a job when the session that served its host ends.
mod park;
/// The host's runtime state under the project's runtime folder.
mod state;
/// The design tool as the host gives it.
mod toolbox;
/// The watcher of HEAD and the job's design branch.
mod watch;

pub use documents::{Attention, LeftJob, WhyLine};
pub use error::Error;
#[cfg(feature = "testing")]
pub use host::{Host, Options, SlowKind, SlowWork, StateEdit, Testing};
pub use jobs::Jobs;
pub use toolbox::DesignTool;
