//! The jobs of this machine: the runtime their sessions run on and the
//! engine of the targets in use, a job's host started in process, and the
//! commands that reach a job with or without its host: `check`, `commit`,
//! `attention` and `why`.

use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use fair_carry::{Engine, Target};
use fair_os::Disk;
use fair_project::{Folder, Opening, Repository};
use fair_protocol::calls::HostCall as _;
use fair_protocol::views::CheckReply;
use fair_protocol::{
    CallRefused, Halted, HostLock, HostMode, Hosts, OnDisk, Service, StartedHost, calls,
};
use fair_run::{CheckCall, CheckId, CheckOn, CheckResult, Checks, DesignCheck, Hear};

use crate::host::{Host, Options};
use crate::{Attention, Error, WhyLine};

/// How often `check` says it still waits.
const CHECK_PROGRESS: Duration = Duration::from_mins(1);

/// The jobs of this machine as the binary and the plugin reach them: each job's host started in process, a job's saved state and its parks where no host runs, and the commands that need no host. It holds the runtime the jobs' sessions run on and the engine of the targets in use, which it builds with the kinds of rows the host raises, so every host's engine holds them.
pub struct Jobs {
    pub(crate) runtime: Arc<dyn fair_agent::Backends>,
    pub(crate) engine: Arc<Engine>,
}

impl Jobs {
    /// The jobs whose sessions run on `runtime` and whose layers are those of `targets`, carried by an engine that also holds the kinds of rows the host raises.
    ///
    /// # Errors
    /// The targets' kinds do not gather into one engine.
    pub fn new(
        runtime: Arc<dyn fair_agent::Backends>,
        targets: &[Box<dyn Target>],
    ) -> Result<Jobs, Error> {
        todo!()
    }

    /// What the jobs open a repository or a design folder with: the language over the engine's kinds, and git access for the host.
    ///
    /// # Errors
    /// The language does not load.
    pub fn opening(&self) -> Result<Opening, Error> {
        todo!()
    }

    /// The runtime a host of the checkout `root` runs its sessions on in `mode`, the one map from a mode to a runtime: the runtime's launcher for background mode, the external backend for external mode, or the serving backend, whose worker is the serving session.
    ///
    /// # Errors
    /// When `root` is in no repository, or the runtime cannot start sessions from this process.
    pub(crate) fn launcher(
        &self,
        root: &Path,
        mode: HostMode,
    ) -> Result<Box<dyn fair_agent::Launcher>, Error> {
        todo!()
    }

    /// What a host whose sessions run on `backend` opens its repository with: the runtime's folder at the top of the checkout, which holds its sessions' worktrees, left out.
    pub(crate) fn opening_for(&self, backend: &dyn fair_agent::Launcher) -> Result<Opening, Error> {
        todo!()
    }

    /// Runs `call` from `dir` until its run ends, or on a running host comes to stand still, with custom prover `limits` for the design check, and gives the check result with the verdict the checks decide; `progress` hears about once a minute while it waits. Inside a checkout it runs on the checkout's standing snapshot, its files as they stand with the job's local files: when `limits` is default, a running host's queue takes it in one call that the host answers when the run ends; otherwise, or with no host, this process runs it in a check checkout of the job's pool. Where `dir` lies in a project below the checkout's top, which holds its own design, and outside any repository, only the design check runs, on that project's own design through `DesignCheck::folder`.
    ///
    /// # Errors
    /// When `call` asks a declared check outside a repository or of a project below its top, the design check finds no design, the project does not read, the tree declares no such check, or a running host refuses the call.
    pub fn check(
        &self,
        dir: &Path,
        call: CheckCall,
        limits: fair_lang::ProverLimits,
        progress: &mut dyn FnMut(&CheckId),
    ) -> Result<CheckResult, Error> {
        todo!()
    }

    /// Commits the local files of the tooled job of the checkout that holds `dir` on its design branch, with its claim, and gives the commit.
    ///
    /// # Errors
    /// When `dir` is in no repository, the project is native, nothing differs, or a host holds the job.
    pub fn commit(
        &self,
        dir: &Path,
        message: Option<&fair_project::CommitMessage>,
        paths: &[fair_base::NamedPath],
    ) -> Result<fair_project::OnLine, Error> {
        todo!()
    }

    /// What waits on a person in the job of the checkout that holds `dir`, from its saved state and event log.
    ///
    /// # Errors
    /// When `dir` is in no repository, or the log does not read.
    pub fn attention(&self, dir: &Path) -> Result<Attention, Error> {
        todo!()
    }

    /// Why line `line` of `path`, relative to `dir`, reads as it does: the commit that last wrote it, the cause its land names and the rulings behind that land.
    ///
    /// # Errors
    /// When `dir` is in no repository, or git cannot read the line.
    pub fn why(
        &self,
        dir: &Path,
        path: &fair_base::RepoPath,
        line: NonZeroUsize,
    ) -> Result<WhyLine, Error> {
        todo!()
    }

    /// Runs every runnable layer adapter program against `root/design` and returns the programs
    /// executed along with all findings stated by judging their outputs.
    ///
    /// # Errors
    /// When the design does not read, a program fails, or a layer fails.
    #[cfg(feature = "testing")]
    pub fn run_adapters(
        &self,
        root: &Path,
        target_dir: Option<&Path>,
    ) -> Result<(Vec<fair_base::RepoPath>, Vec<fair_lang::Finding>), Error> {
        todo!()
    }

    /// Writes every derived file produced for `root`'s design under `out_dir` (whether or not
    /// `root` already holds the same bytes), returning the relative paths written.
    ///
    /// # Errors
    /// When the design does not read, a derive fails, or writing fails.
    #[cfg(feature = "testing")]
    pub fn write_derived(
        &self,
        root: &Path,
        out_dir: &Path,
    ) -> Result<Vec<fair_base::RepoPath>, Error> {
        todo!()
    }
}

/// The design folder of the project whose folder is `project`.
fn design_dir_of(project: &Path) -> PathBuf {
    todo!()
}

/// The design check `call` asks of the project that holds `dir` below `root`, the top of its checkout, read in place through `design_check`; `None` where `dir` lies in no project below the top.
///
/// # Errors
/// When `call` asks a declared check of such a project, or the project does not read.
fn check_below(
    root: &Path,
    dir: &Path,
    call: &CheckCall,
    design_check: &DesignCheck,
    opening: &Opening,
) -> Result<Option<CheckResult>, Error> {
    todo!()
}

/// A host starts in the mode asked, or the one its job ran in, on the runtime [`Jobs::launcher`] gives for that mode.
impl Hosts for Jobs {
    fn check_below(
        &self,
        root: &Path,
        dir: &Path,
        call: &CheckCall,
    ) -> Result<Option<CheckReply>, fair_protocol::Error> {
        todo!()
    }

    fn start(
        &self,
        lock: HostLock,
        mode: Option<HostMode>,
        paused: bool,
    ) -> Result<StartedHost, fair_protocol::Error> {
        todo!()
    }
}
