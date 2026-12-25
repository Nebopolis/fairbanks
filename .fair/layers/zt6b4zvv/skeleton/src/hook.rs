//! The plugin's answers to what a runtime's hooks report. At a turn's end
//! the host says whether a launched session's turn may end; a session that
//! starts is told how to begin, and one that resumes is told what to check
//! next, each in the words of its role; a session that ends parks the workers
//! of each job whose host it served. Who the session is comes from the
//! protocol's one answer.

use std::path::Path;
use std::time::Duration;

use fair_agent::{Hook, HookAnswer, Hooked, SessionId};
use fair_protocol::calls::{self, Connection, HostCall as _};
use fair_protocol::{HostlessTurn, JobStanding, OnDisk, Role};

use crate::words::{HookLine, Unserved, rendered};
use crate::{Error, Plugin};

/// How long the turn-end hook waits for the host's answer before it lets the turn end; the plugin's hook timeout is longer.
const TURN_WAIT: Duration = Duration::from_secs(100);

impl Plugin {
    /// Answers what a runtime's hook reports of a session.
    pub(crate) fn answer_hook(&self, hooked: &Hooked) -> Result<Option<HookAnswer>, Error> {
        todo!()
    }

    /// Asks the job's host whether the session's turn may end; with no host, a worker parks or is noted, while the job supervisor ends cleanly without parking.
    fn turn_ends(
        &self,
        job: &Path,
        session: &SessionId,
        role: Role,
    ) -> Result<Option<HookAnswer>, Error> {
        todo!()
    }
}
