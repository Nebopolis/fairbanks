//! The fairbanks parts of an agent runtime's plugin: the MCP server every
//! session runs, the answers to a runtime's hooks at a turn's end and a
//! session's start, resume and end, the feed that delivers lines to a session, and
//! the exec of a new build in place. It speaks `fair-protocol` and performs
//! the actions, whatever host answers: it reaches a host only through the
//! protocol's calls, takes who a session is from the protocol's one answer,
//! [`fair_protocol::UserDir::home`], and where a job stands from
//! [`fair_protocol::OnDisk::standing`], and starts and parks jobs through
//! [`fair_protocol::HostSide`], which the binary gives it. A session is who
//! its runtime says: the id and launch name [`Plugin`]'s runtime hands this
//! process, never its directory, and a session with a launch name is never a
//! person's. What a runtime says of itself comes in [`Plugin`]: the metadata
//! it wants on a tool's listing and how a person's session arms its feed.
//! Every word a session reads is rendered here through [`words`] from the
//! owners' typed text.

#![deny(dead_code, unreachable_pub, unnameable_types)]
#![forbid(clippy::disallowed_methods, clippy::disallowed_types)]

/// What the plugin's commands fail with.
mod error;
/// The feed that delivers lines to a session.
mod feed;
/// The answers to what a runtime's hooks report.
mod hook;
/// The plugin's one entry.
mod plugin;
/// The exec of a new build in place.
mod restart;
/// The MCP server every session runs.
mod server;
/// MCP's framing of a tool's listing and result.
mod tools;
/// The words a session reads, rendered from the owners' typed text.
mod words;

#[cfg(test)]
mod tests;

pub use error::{Error, warn};
pub use feed::FeedMarks;
pub use plugin::Plugin;
pub use server::Carry;
