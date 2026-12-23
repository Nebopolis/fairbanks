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
        if let Hook::Ended { replaced } = hooked.hook {
            // A session that another takes the place of keeps its tool server, and the hosts it serves with it.
            if !replaced {
                self.host.session_ended(&self.user.jobs())?;
            }
            return Ok(None);
        }
        // The session is who its runtime says, whatever directory the hook reports.
        let cwd = fair_os::Places::working().unwrap_or_default();
        let home = self.user.home(&self.caller(), &cwd);
        let role = crate::words::role_of(&home);
        if home.unrecorded() {
            let note = matches!(hooked.hook, Hook::TurnEnds)
                .then(|| HookAnswer::Note(rendered(&Unserved::Unrecorded, role)));
            return Ok(note);
        }
        Ok(match hooked.hook {
            Hook::TurnEnds => match (home.root(), role) {
                (Some(job), Role::Works(_) | Role::Supervises) => {
                    self.turn_ends(job, &hooked.session, role)?
                }
                (None, _) | (Some(_), Role::Drives | Role::Serves | Role::Orchestrates) => None,
            },
            Hook::Started => {
                let text = rendered(&HookLine::Started, role);
                (!text.is_empty()).then_some(HookAnswer::Context(text))
            }
            Hook::Resumed => {
                let text = rendered(&HookLine::Resumed, role);
                (!text.is_empty()).then_some(HookAnswer::Prompt(text))
            }
            Hook::Ended { .. } => None,
        })
    }

    /// Asks the job's host whether the session's turn may end; with no host, a worker parks or is noted, while the job supervisor ends cleanly without parking.
    fn turn_ends(
        &self,
        job: &Path,
        session: &SessionId,
        role: Role,
    ) -> Result<Option<HookAnswer>, Error> {
        // A host that ended or restarts holds no turn: its restart wakes the worker on its task.
        // When whether a host runs is not known (`Unreached`), the turn ends and nothing parks.
        match OnDisk.standing(job, self.caller()) {
            JobStanding::Served(host) => {
                let reply =
                    calls::TurnEnds {}.on(&Connection::Socket(host.with_timeout(TURN_WAIT)));
                let told = reply.answered().flatten();
                Ok(told.map(|told| HookAnswer::KeepTurn(rendered(&told, role))))
            }
            JobStanding::Restarting | JobStanding::Unreached(_) => Ok(None),
            JobStanding::Parked | JobStanding::Idle => match role {
                Role::Works(_) => {
                    // The session that served the host ended, and this session's turn is over, so it parks.
                    let unserved = match self.host.turn_ended(job, session)? {
                        HostlessTurn::Parked => Unserved::Parked,
                        HostlessTurn::Noted => Unserved::NoHost,
                    };
                    Ok(Some(HookAnswer::Note(rendered(&unserved, role))))
                }
                Role::Supervises | Role::Drives | Role::Serves | Role::Orchestrates => Ok(None),
            },
        }
    }
}
