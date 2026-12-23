//! The plugin's one entry, which each command the runtime runs calls.

use std::io::Write;
use std::num::NonZeroU64;
use std::path::Path;
use std::sync::Arc;

use fair_agent::{Answered, PluginHook, SessionSide};
use fair_os::WakingLines;
use fair_protocol::{Caller, HostSide, UserDir};

use crate::feed::Retry;
use crate::restart::{Build, Swap};
use crate::server::IDLE_CHECK;
use crate::{Carry, Error, FeedMarks};

/// The plugin on this machine: the runtime its sessions run in, the user's directory, the host side it starts and parks jobs through, a new build to exec onto, and what the runtime wants on a tool's listing and says of a person's feed. It finds jobs, who a session is and where a job stands as the protocol reads them on disk.
pub struct Plugin {
    /// The runtime this process runs in, which names its session by the id and launch name it gave, and reads and answers its hooks.
    pub(crate) runtime: Arc<dyn SessionSide>,
    /// This machine's user directory: the list of jobs, and each session's record for its feed.
    pub(crate) user: UserDir,
    /// Starts a job's host in process, and reads and parks a job no host serves.
    pub(crate) host: Arc<dyn HostSide>,
    /// Runs configured external orchestrator commands.
    pub(crate) runner: Arc<dyn fair_os::Runner>,
    /// Restarts a long-running command on a new build, when one replaces the binary.
    pub(crate) swap: Option<Box<dyn Swap>>,
    /// The longest tool result the runtime keeps inline, in characters, which the listing of a tool whose result runs long, as the brief's does, asks for; none for a runtime with no limit.
    pub(crate) inline_result_chars: Option<NonZeroU64>,
    /// How a person's session arms the feed that brings it its events on this runtime, which the server's instructions and the `start` tool say.
    pub(crate) arms_feed: fair_base::CrateWords,
}

impl Plugin {
    /// Builds the plugin for `runtime`, `user`, `host`, and the runtime's feed-arming words `arms_feed`, watching the running binary for in-place restarts.
    #[must_use]
    pub fn new(
        runtime: Arc<dyn SessionSide>,
        user: UserDir,
        host: Arc<dyn HostSide>,
        arms_feed: fair_base::CrateWords,
    ) -> Plugin {
        Plugin {
            runtime,
            user,
            host,
            runner: Arc::new(fair_os::Processes),
            swap: Build::current().map(|build| Box::new(build) as Box<dyn Swap>),
            inline_result_chars: None,
            arms_feed,
        }
    }

    /// Sets the longest tool result the runtime keeps inline, in characters, which the listing of a tool whose result runs long asks for.
    #[must_use]
    pub fn with_inline_result_chars(mut self, chars: NonZeroU64) -> Plugin {
        self.inline_result_chars = Some(chars);
        self
    }

    /// Replaces the in-place restart seam for unit tests.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn with_swap(mut self, swap: Option<Box<dyn Swap>>) -> Plugin {
        self.swap = swap;
        self
    }

    /// Replaces the external process runner seam for unit tests.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn with_runner(mut self, runner: Arc<dyn fair_os::Runner>) -> Plugin {
        self.runner = runner;
        self
    }

    /// Serves MCP for this process's session, working in `cwd`, as newline-delimited JSON-RPC until `input` ends; a session a job launched as a worker gets the worker tools, and any other session a person's. `carry` is what the process this one replaced carried.
    ///
    /// # Errors
    /// When reading `input` or writing `output` fails.
    pub fn serve(
        self,
        cwd: &Path,
        carry: Option<Carry>,
        input: WakingLines,
        output: impl Write + Send,
    ) -> Result<(), Error> {
        crate::server::serve(self, cwd, carry, input, output)
    }

    /// Delivers this process's session's feed through its runtime, reconnecting whenever a host is away: a launched session hears its job's host, and any other session each host its server reached. `marks` is what the feed delivered before it restarted. A process outside any session has no feed, and returns at once.
    ///
    /// # Errors
    /// When the runtime fails to deliver a line.
    pub fn feed(self, marks: FeedMarks) -> Result<(), Error> {
        let pace: Arc<dyn crate::feed::Pace> = Arc::new(Retry);
        crate::feed::run(self, marks, &pace)
    }

    /// Answers what the plugin's hook `hook` reports, which the runtime reads from its standard input, in the form the runtime reads.
    ///
    /// # Errors
    /// When the runtime does not read the hook's input, or a session that served a host ends and its workers cannot be parked.
    pub fn hook(&self, hook: PluginHook) -> Result<Answered, Error> {
        let hooked = self.runtime.report(hook)?;
        let answer = self.answer_hook(&hooked)?;
        Ok(self.runtime.answered(answer))
    }

    /// This process's standard input a line at a time: where it is a socket, a wait of [`IDLE_CHECK`] gives the server an idle moment, in which it may restart on a new build.
    #[must_use]
    pub fn stdin() -> WakingLines {
        fair_os::Stdin::lines_waking(IDLE_CHECK)
    }

    /// Who this process's connections to a host speak for: its session as its runtime names it.
    pub(crate) fn caller(&self) -> Caller {
        Caller::of(self.runtime.as_ref())
    }
}
