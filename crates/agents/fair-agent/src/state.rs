//! A session's state as its runtime sees it.

use serde::{Deserialize, Serialize};

/// A session's state as its runtime sees it, saved as its word in snake case.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, fair_base::Leaf)]
#[serde(rename_all = "snake_case")]
pub enum SessionState {
    /// In a turn.
    Working,
    /// Between turns, waiting to be woken, with or without a process.
    Idle,
    /// Waiting on a permission or another prompt.
    Blocked,
    /// Ended with an error.
    Failed,
    /// Stopped, whoever stopped it: the caller's park or retire, or anything outside the caller.
    Stopped,
}

impl SessionState {
    /// Whether it no longer runs: stopped or failed.
    #[must_use]
    pub fn ended(self) -> bool {
        match self {
            SessionState::Stopped | SessionState::Failed => true,
            SessionState::Working | SessionState::Idle | SessionState::Blocked => false,
        }
    }

    /// Whether it waits outside a turn: idle, or blocked on a prompt no one answers.
    #[must_use]
    pub fn waiting(self) -> bool {
        match self {
            SessionState::Idle | SessionState::Blocked => true,
            SessionState::Working | SessionState::Failed | SessionState::Stopped => false,
        }
    }
}
