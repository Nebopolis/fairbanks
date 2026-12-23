//! What a runtime's hook reports of one of its sessions, the caller's
//! answer, and that answer in the form the runtime reads.

use crate::SessionId;

/// A hook the caller's plugin registers, sealed.
mod plugin;

pub use plugin::PluginHook;

/// What a runtime's hook reports of one of its sessions. The session's launch name is [`crate::SessionSide::name`]'s.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hooked {
    /// The session, by the id its runtime gave it at launch.
    pub session: SessionId,
    /// What happened.
    pub hook: Hook,
}

/// What a runtime's hook reports happened to a session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hook {
    /// Its turn ends; the caller may keep it in its turn.
    TurnEnds,
    /// It started.
    Started,
    /// It started again after a park.
    Resumed,
    /// It ended, keeping its conversation; `replaced` when another session takes its place under the same runtime process.
    Ended {
        /// Another session takes its place under the same runtime process.
        replaced: bool,
    },
}

/// What a caller answers a hook.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HookAnswer {
    /// Keep the session in its turn, with what to tell it.
    KeepTurn(String),
    /// Let the turn end, with a line the person sees.
    Note(String),
    /// Add this to what the session knows as it starts.
    Context(String),
    /// Start a turn of the session with this text.
    Prompt(String),
}

/// What a hook's process prints and exits with, in the form its runtime reads.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Answered {
    /// What it prints on stdout.
    pub out: String,
    /// What it prints on stderr.
    pub err: String,
    /// Its exit code.
    pub code: u8,
}
