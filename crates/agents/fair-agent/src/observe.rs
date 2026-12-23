//! What a runtime sees of its sessions: each one's state and place, the
//! tokens it used, and the usage limit its latest turn ended on.

use std::path::PathBuf;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use crate::{SessionId, SessionName, SessionState};

/// The usage limit of the login a session runs under, which ended the session's latest turn: no session of that login runs a turn until it resets.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Limit {
    /// The login, by the folder its runtime keeps it in.
    pub login: PathBuf,
    /// The limit and its reset, in the runtime's words.
    pub said: fair_base::CrateWords,
    /// When it resets.
    pub resets: SystemTime,
}

impl Limit {
    /// Whether it still holds at `now`.
    #[must_use]
    pub fn holds(&self, now: SystemTime) -> bool {
        now < self.resets
    }
}

fair_base::words!(Limit: fair_base::Cited {
    Limit { login, said, .. } => ["the usage limit of login ", text(login.display()), ": ", then(said)],
});

/// The tokens a session has used so far.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, fair_base::Leaf)]
pub struct Usage {
    /// Prompt tokens over every turn, cache reads and writes included.
    pub input: u64,
    /// Tokens the session wrote over every turn.
    pub output: u64,
    /// The prompt size of its latest turn, which is how full its context is.
    pub context: u64,
}

/// Where a session runs, against the worktree its launch name names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Location {
    /// Its directory is in the worktree of this name.
    Inside(SessionName),
    /// Only its name places it: it never entered its worktree, or it has none, or its name does not read.
    Outside(Option<SessionName>),
}

/// One session as observed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Observed {
    /// Its id.
    pub id: SessionId,
    /// Where it runs.
    pub location: Location,
    /// Its state.
    pub state: SessionState,
    /// Its usage as the runtime reads it now, which moves as it makes progress; none when the runtime has no measure of it.
    pub usage: Option<Usage>,
    /// The usage limit its latest turn ended on, whether or not it still holds; none when its latest turn ended otherwise or the runtime cannot tell.
    pub limit: Option<Limit>,
}
