//! A runtime for a caller's tests: it starts nothing, records every call,
//! and reports the states a test sets.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use fair_base::{BranchName, ModelName, Tier};

use crate::{
    Access, AgentError, Answered, Backend, Backends, HookAnswer, Hooked, Invalid, Launch, Launcher,
    Limit, Location, Observed, PlacedLaunch, PluginHook, SessionId, SessionName, SessionSide,
    SessionState, Sessions, Usage, Workdir, Worktrees,
};

/// A runtime that starts nothing and records every call. Clones share one record, so a test keeps a clone after handing one to the caller; each clone keeps the main root [`Fake::at`] gave it. Its sessions are its own. Those that work in a worktree of their own make it under `.fake/worktrees`, on a branch of `fake-` and the session's name, which a test makes in their place; with [`Fake::in_caller_worktrees`] they work in checkouts the caller makes.
#[derive(Clone, Debug, Default)]
pub struct Fake {
    record: Arc<Mutex<Record>>,
    root: PathBuf,
    /// The caller makes every session's checkout.
    caller_made: bool,
}

#[derive(Debug, Default)]
struct Record {
    launched: Vec<(SessionId, Launch, Workdir)>,
    woken: Vec<SessionId>,
    /// Stopped sessions a wake started again.
    resumed: Vec<SessionId>,
    /// Sessions removed after their retire.
    removed: Vec<SessionId>,
    /// Directories forgotten at job finish.
    forgotten: Vec<PathBuf>,
    /// Each session the fake knows, with its state.
    states: BTreeMap<SessionId, SessionState>,
    /// The runtime's words for each session that failed with a reason.
    why: BTreeMap<SessionId, fair_base::CrateWords>,
    /// The usage of each session a test said made progress; the rest read none.
    usage: BTreeMap<SessionId, Usage>,
    /// The usage limit each session's latest turn ended on, as a test said.
    limits: BTreeMap<SessionId, Limit>,
    /// The longest a working session may show no progress, once a test makes the fake measure progress.
    quiet: Option<Duration>,
    /// The fullest a session's context may be to take a new task, once a test bounds it.
    fullest: Option<u64>,
}

impl Record {
    /// The state of `session`, which the fake must know.
    fn known(&mut self, session: &SessionId) -> Result<&mut SessionState, AgentError> {
        (self.states.get_mut(session)).ok_or_else(|| AgentError::not_found(session.clone()))
    }
}

impl Fake {
    /// A runtime with no sessions.
    #[must_use]
    pub fn new() -> Fake {
        Fake::default()
    }

    /// This fake, sharing its record, with its worktrees under the main root `main`.
    #[must_use]
    pub fn at(&self, main: &Path) -> Fake {
        Fake {
            root: main.to_path_buf(),
            ..self.clone()
        }
    }

    /// This fake, sharing its record, whose sessions work in checkouts the caller makes, as a runtime whose sessions run in the caller's clones does.
    #[must_use]
    pub fn in_caller_worktrees(&self) -> Fake {
        Fake {
            caller_made: true,
            ..self.clone()
        }
    }

    fn with<T>(&self, f: impl FnOnce(&mut Record) -> T) -> T {
        f(&mut self.record.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Every launch so far, with the id it returned and where the fake placed it.
    #[must_use]
    pub fn launched(&self) -> Vec<(SessionId, Launch, Workdir)> {
        self.with(|r| r.launched.clone())
    }

    /// Every launch so far of a session of `access`, with the id it returned and where the fake placed it.
    #[must_use]
    pub fn launched_as(&self, access: Access) -> Vec<(SessionId, Launch, Workdir)> {
        self.with(|r| {
            (r.launched.iter())
                .filter(|(_, launch, _)| launch.access() == access)
                .cloned()
                .collect()
        })
    }

    /// Every session woken so far, once per wake; the lines it heard went on the caller's feed.
    #[must_use]
    pub fn woken(&self) -> Vec<SessionId> {
        self.with(|r| r.woken.clone())
    }

    /// Every stopped session a wake started again so far.
    #[must_use]
    pub fn resumed(&self) -> Vec<SessionId> {
        self.with(|r| r.resumed.clone())
    }

    /// Every session removed so far.
    #[must_use]
    pub fn removed(&self) -> Vec<SessionId> {
        self.with(|r| r.removed.clone())
    }

    /// Every directory forgotten so far.
    #[must_use]
    pub fn forgotten(&self) -> Vec<PathBuf> {
        self.with(|r| r.forgotten.clone())
    }

    /// Sets the state `observe` reports for a session.
    pub fn set_state(&self, session: &SessionId, state: SessionState) {
        self.with(|r| {
            r.states.insert(session.clone(), state);
            if !state.ended() {
                r.why.remove(session);
            }
        });
    }

    /// Ends a session as failed, as its runtime would, with `why` in the runtime's words, which `why_ended` then gives.
    pub fn fail(&self, session: &SessionId, why: fair_base::CrateWords) {
        self.with(|r| {
            r.states.insert(session.clone(), SessionState::Failed);
            r.why.insert(session.clone(), why);
        });
    }

    /// Makes the fake a runtime that measures its sessions' progress, whose working sessions may show none for `quiet`.
    pub fn measure_progress(&self, quiet: Duration) {
        self.with(|r| r.quiet = Some(quiet));
    }

    /// Says `session` made progress: its usage moves.
    pub fn progress(&self, session: &SessionId) {
        self.with(|r| r.usage.entry(session.clone()).or_default().output += 1);
    }

    /// Makes the fake a runtime that measures its sessions' context, whose sessions take a new task while their context is at most `tokens`.
    pub fn bound_context(&self, tokens: u64) {
        self.with(|r| r.fullest = Some(tokens));
    }

    /// Says `session`'s context holds `tokens`.
    pub fn fill(&self, session: &SessionId, tokens: u64) {
        self.with(|r| r.usage.entry(session.clone()).or_default().context = tokens);
    }

    /// Says `session`'s latest turn ended on `limit`, or with none on no limit, as a turn that replied only with its login's limit, or a later turn, would.
    pub fn limit(&self, session: &SessionId, limit: Option<Limit>) {
        self.with(|r| {
            r.limits.remove(session);
            if let Some(limit) = limit {
                r.limits.insert(session.clone(), limit);
            }
        });
    }

    /// Forgets a session, as when it went away outside the caller, so waking or parking it fails.
    pub fn lose(&self, session: &SessionId) {
        self.with(|r| {
            r.states.remove(session);
            r.why.remove(session);
        });
    }
}

impl Backends for Fake {
    /// The fake, with its worktrees under `main`.
    fn backend(&self, main: &Path) -> Box<dyn Backend> {
        Box::new(self.at(main))
    }

    fn launcher(&self, main: &Path) -> Result<Box<dyn Launcher>, AgentError> {
        Ok(Box::new(self.at(main)))
    }
}

impl Launcher for Fake {
    fn launch(&self, placed: PlacedLaunch<'_>) -> Result<SessionId, AgentError> {
        Ok(self.with(|r| {
            let id = SessionId::made("fake", r.launched.len() as u128 + 1);
            let (launch, workdir) = (placed.launch().clone(), placed.workdir().clone());
            r.launched.push((id.clone(), launch, workdir));
            r.states.insert(id.clone(), SessionState::Working);
            id
        }))
    }
}

/// Where the fake's sessions' worktrees lie, each in `folder`.
#[derive(Debug)]
struct FakeWorktrees {
    folder: PathBuf,
}

impl Worktrees for FakeWorktrees {
    fn folder(&self) -> &Path {
        &self.folder
    }

    fn branch(&self, name: &SessionName) -> BranchName {
        fair_base::fixed!(BranchName, "fake").dashed(name.as_branch())
    }

    fn ignore(&self) -> Option<fair_base::RepoDir> {
        Some(fair_base::fixed!(fair_base::RepoDir, ".fake"))
    }
}

impl Backend for Fake {
    fn sessions(&self) -> Sessions {
        let made = || -> Arc<dyn Worktrees> {
            Arc::new(FakeWorktrees {
                folder: self.root.join(".fake/worktrees"),
            })
        };
        Sessions::own((!self.caller_made).then(made))
    }

    fn model(&self, tier: Tier) -> Option<ModelName> {
        tier.to_string().parse::<ModelName>().ok()
    }

    fn wake(&self, session: &SessionId) -> Result<(), AgentError> {
        self.with(|r| {
            let state = r.known(session)?;
            let resumed = state.ended();
            if resumed {
                *state = SessionState::Idle;
                r.resumed.push(session.clone());
            }
            if resumed {
                r.why.remove(session);
            }
            r.woken.push(session.clone());
            Ok(())
        })
    }

    fn park(&self, session: &SessionId) -> Result<(), AgentError> {
        self.with(|r| {
            *r.known(session)? = SessionState::Stopped;
            Ok(())
        })
    }

    fn observe(&self) -> Result<Vec<Observed>, AgentError> {
        Ok(self.with(|r| {
            (r.launched.iter())
                .filter_map(|(id, launch, workdir)| {
                    let state = *r.states.get(id)?;
                    let location = if workdir.worktree() && !state.ended() {
                        Location::Inside(launch.name().clone())
                    } else {
                        Location::Outside(Some(launch.name().clone()))
                    };
                    Some(Observed {
                        id: id.clone(),
                        location,
                        state,
                        usage: r.usage.get(id).copied(),
                        limit: r.limits.get(id).cloned(),
                    })
                })
                .collect()
        }))
    }

    fn longest_quiet(&self) -> Option<Duration> {
        self.with(|r| r.quiet)
    }

    fn fullest_context(&self) -> Option<u64> {
        self.with(|r| r.fullest)
    }

    fn retire(&self, session: &SessionId) -> Result<(), AgentError> {
        // A session the fake does not know has stopped for good.
        self.with(|r| {
            if let Some(state) = r.states.get_mut(session) {
                *state = SessionState::Stopped;
            }
        });
        Ok(())
    }

    fn remove(&self, session: &SessionId) -> Result<(), AgentError> {
        self.with(|r| {
            r.states.remove(session);
            r.why.remove(session);
            r.removed.push(session.clone());
        });
        Ok(())
    }

    fn forget(&self, dir: &Path) -> Result<(), AgentError> {
        self.with(|r| r.forgotten.push(dir.to_path_buf()));
        Ok(())
    }

    fn usage(&self, session: &SessionId) -> Option<Usage> {
        self.with(|r| r.usage.get(session).copied())
    }

    fn why_ended(&self, session: &SessionId) -> Result<Option<fair_base::CrateWords>, AgentError> {
        Ok(self.with(|r| r.why.get(session).cloned()))
    }
}

/// A fake process-side runtime for tests: reports the configured session id, launch name, and hook replacement flag, and records every feed line delivered through [`SessionSide::deliver`].
#[derive(Clone, Debug, Default)]
pub struct FakeSession {
    session: Option<SessionId>,
    name: Option<SessionName>,
    replaced: bool,
    delivered: Arc<Mutex<Vec<String>>>,
}

impl FakeSession {
    /// A fake session side with the given `session` id and launch `name`.
    #[must_use]
    pub fn new(session: Option<SessionId>, name: Option<SessionName>) -> FakeSession {
        FakeSession {
            session,
            name,
            replaced: false,
            delivered: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// Marks whether a session-end hook reports that the session was replaced (such as `/clear`).
    #[must_use]
    pub fn replaced(mut self, replaced: bool) -> FakeSession {
        self.replaced = replaced;
        self
    }

    /// Every feed line delivered to this session so far, in order.
    #[must_use]
    pub fn delivered(&self) -> Vec<String> {
        self.delivered
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl SessionSide for FakeSession {
    fn session(&self) -> Option<SessionId> {
        self.session.clone()
    }

    fn name(&self) -> Option<SessionName> {
        self.name.clone()
    }

    fn report(&self, hook: PluginHook) -> Result<Hooked, AgentError> {
        let hook = hook.reports(self.replaced);
        let session = self.session.clone().ok_or_else(|| {
            AgentError::invalid(Invalid::Hook(fair_base::said!(
                "fake session has no session id"
            )))
        })?;
        Ok(Hooked { session, hook })
    }

    fn answered(&self, answer: Option<HookAnswer>) -> Answered {
        Answered {
            out: format!("{answer:?}"),
            ..Answered::default()
        }
    }

    fn deliver(&self, line: &str) -> Result<(), AgentError> {
        self.delivered
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(line.to_owned());
        Ok(())
    }
}
