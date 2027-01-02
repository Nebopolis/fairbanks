//! The jobs of this machine: the runtime their sessions run on and the
//! engine of the targets in use, a job's host started in process, and the
//! commands that reach a job with or without its host: `check`, `commit`,
//! `attention` and `why`.

use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use fair_carry::{Engine, Target};
use fair_lang::{EachBelow, KeepsChecks};
use fair_os::Disk;
use fair_project::{Folder, Opening, Repository};
use fair_protocol::calls::HostCall as _;
use fair_protocol::views::CheckReply;
use fair_protocol::{
    CallRefused, Halted, HostLock, HostMode, Hosts, OnDisk, Service, StartAsk, StartedHost, calls,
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
    /// What decides the goals of each design they open.
    each: EachBelow,
    /// Where the checks of the whole designs they open are kept, none where each check asks every goal.
    kept: Option<Arc<dyn KeepsChecks>>,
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
        let engine = Engine::new(targets)?;
        Ok(Jobs {
            runtime,
            engine: Arc::new(engine),
            each: fair_os::on_each_core,
            kept: None,
        })
    }

    /// The jobs with the goals of each design decided by `each`, in place of one on each core.
    #[must_use]
    pub fn deciding_by(self, each: EachBelow) -> Jobs {
        Jobs { each, ..self }
    }

    /// The jobs with the check of each whole design made from the nearest that `kept` holds, and kept there. A check of one part of a design asks its goals again.
    #[must_use]
    pub fn keeping_checks(self, kept: Arc<dyn KeepsChecks>) -> Jobs {
        Jobs {
            kept: Some(kept),
            ..self
        }
    }

    /// What the jobs open a repository or a design folder with: the language over the engine's kinds, and git access for the host.
    ///
    /// # Errors
    /// The language does not load.
    pub fn opening(&self) -> Result<Opening, Error> {
        self.opening_without(&[])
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
        Ok(match mode {
            HostMode::InSession => Box::new(fair_agent::ServingBackend),
            HostMode::External => Box::new(fair_agent::ExternalBackend),
            HostMode::Background => {
                let opening = self.opening()?;
                let main = crate::opening::open(root, &opening)?.main_checkout();
                self.runtime.launcher(&main)?
            }
        })
    }

    /// What a host whose sessions run on `backend` opens its repository with: the runtime's folder at the top of the checkout, which holds its sessions' worktrees, left out.
    pub(crate) fn opening_for(&self, backend: &dyn fair_agent::Launcher) -> Result<Opening, Error> {
        let folders: Vec<fair_base::RepoDir> = backend.sessions().ignore().into_iter().collect();
        self.opening_without(&folders)
    }

    fn opening_without(&self, folders: &[fair_base::RepoDir]) -> Result<Opening, Error> {
        let opening = crate::opening::opening(self.engine.kinds().clone(), folders)?;
        let opening = opening.deciding_by(self.each);
        Ok(match &self.kept {
            Some(kept) => opening.keeping_checks(Arc::clone(kept)),
            None => opening,
        })
    }

    /// Runs `call` from `dir` until its run ends, or on a running host comes to stand still, its design check asking the goals as `asking` says, and gives the check result with the verdict the checks decide; `progress` hears about once a minute while it waits. Inside a checkout it runs on the checkout's standing snapshot, its files as they stand with the job's local files: when `asking` is the default, a running host's queue takes it in one call that the host answers when the run ends; otherwise, or with no host, this process runs it in a check checkout of the job's pool. Where `dir` lies in a project below the checkout's top, which holds its own design, and outside any repository, only the design check runs, on that project's own design through `DesignCheck::folder`.
    ///
    /// # Errors
    /// When `call` asks a declared check outside a repository or of a project below its top, the design check finds no design, the project does not read, the tree declares no such check, or a running host refuses the call.
    pub fn check(
        &self,
        dir: &Path,
        call: CheckCall,
        asking: fair_run::Asking,
        progress: &mut dyn FnMut(&CheckId),
    ) -> Result<CheckResult, Error> {
        let opening = self.opening()?;
        let design_check = self.engine.design_check().asking(asking);
        let repo = match crate::opening::open(dir, &opening) {
            Ok(repo) => repo,
            Err(err) if err.kind() == fair_base::Failure::NOT_FOUND => {
                if let Some(result) = design_check.folder(&design_dir_of(dir), &opening, &call)? {
                    return Ok(result);
                }
                return Err(err);
            }
            Err(err) => return Err(err),
        };
        if let Some(result) = check_below(repo.root(), dir, &call, &design_check, &opening)? {
            return Ok(result);
        }
        let check_id = call.check();
        let top_design = Folder::design_of(repo.root())?;
        if check_id.is_design() && top_design.is_none() {
            return Err(no_design(repo.root(), dir));
        }
        if asking.is_default()
            && let Some(client) = OnDisk
                .standing(repo.root(), fair_protocol::Caller::default())
                .client()?
        {
            let (tx, rx) = crossbeam_channel::bounded(1);
            return std::thread::scope(|scope| {
                scope.spawn(move || {
                    let _ = tx.send(call.on(&fair_protocol::calls::Connection::Socket(client)));
                });
                loop {
                    match rx.recv_timeout(CHECK_PROGRESS) {
                        Ok(reply) => {
                            return match reply? {
                                CheckReply::Ran { result, .. } => Ok(result),
                                CheckReply::Queued(_) => Err(Error::from(Halted::Unended)),
                            };
                        }
                        Err(crossbeam_channel::RecvTimeoutError::Timeout) => {
                            progress(&check_id);
                        }
                        Err(crossbeam_channel::RecvTimeoutError::Disconnected) => {
                            return Err(Error::from(Halted::Unended));
                        }
                    }
                }
            });
        }
        if !repo.has_design_branch()?
            && let Some(design_dir) = top_design
            && let Some(result) = design_check.folder(&design_dir, &opening, &call)?
        {
            return Ok(result);
        }
        let local = repo.local_files()?;
        let on = CheckOn::standing(&repo, dir, &local)?;
        let ask = on.ask(call.clone())?;
        let machine = fair_project::Machine::read(repo.root(), &repo.main_checkout())?;
        let checks = Checks::of(
            design_check.answering(&call),
            &repo,
            machine.checks,
            Arc::new(fair_os::Processes),
        );
        let (heard, result) = crossbeam_channel::bounded(1);
        let hear = Hear::new(move |result| {
            let _ = heard.send(result);
        });
        checks.start(&ask, fair_run::RunNumber::from(1), hear);
        loop {
            match result.recv_timeout(CHECK_PROGRESS) {
                Ok(result) => return Ok(result),
                Err(crossbeam_channel::RecvTimeoutError::Timeout) => {
                    progress(&check_id);
                }
                Err(crossbeam_channel::RecvTimeoutError::Disconnected) => {
                    return Err(Error::from(Halted::Unended));
                }
            }
        }
    }

    /// Each check that [`Jobs::check`] from `dir` runs by its name.
    ///
    /// # Errors
    /// When `dir` is in no repository or in a project below the top of one, where only the design check runs, the project has no design, or it does not read.
    pub fn checks(&self, dir: &Path) -> Result<Vec<fair_run::CheckAsk>, Error> {
        let repo = crate::opening::open(dir, &self.opening()?)?;
        if let Some((project, _)) = project_below(repo.root(), dir)? {
            let top = repo.root().to_path_buf();
            return Err(CallRefused::NestedProject { project, top }.into());
        }
        if Folder::design_of(repo.root())?.is_none() {
            return Err(no_design(repo.root(), dir));
        }
        Ok(CheckOn::standing(&repo, dir, &repo.local_files()?)?.named())
    }

    /// The folder of the design that [`Jobs::check`] from `dir` judges.
    ///
    /// # Errors
    /// When there is none, or the project does not read.
    pub fn design_dir(&self, dir: &Path) -> Result<PathBuf, Error> {
        let repo = match crate::opening::open(dir, &self.opening()?) {
            Ok(repo) => repo,
            Err(err) if err.kind() == fair_base::Failure::NOT_FOUND => {
                return Ok(design_dir_of(dir));
            }
            Err(err) => return Err(err),
        };
        if let Some((_, design_dir)) = project_below(repo.root(), dir)? {
            return Ok(design_dir);
        }
        Folder::design_of(repo.root())?.ok_or_else(|| no_design(repo.root(), dir))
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
        let opening = self.opening()?;
        let repo = crate::opening::open(dir, &opening)?;
        let claimed = Repository::claim(repo.root())?;
        let Some(claim) = claimed else {
            let Some(client) = OnDisk
                .standing(repo.root(), fair_protocol::Caller::default())
                .client()?
            else {
                return Err(Error::from(CallRefused::NoSocket));
            };
            let committed = fair_protocol::calls::HostCall::on(
                calls::Commit {
                    message: message.cloned(),
                    paths: paths.to_vec(),
                },
                &fair_protocol::calls::Connection::Socket(client),
            )?;
            return Ok(committed);
        };
        let design = repo.writer(&claim)?.commit_local(message, paths)?;
        Ok(fair_project::OnLine::from(design))
    }

    /// What waits on a person in the job of the checkout that holds `dir`, from its saved state and event log.
    ///
    /// # Errors
    /// When `dir` is in no repository, or the log does not read.
    pub fn attention(&self, dir: &Path) -> Result<Attention, Error> {
        let opening = self.opening()?;
        let repo = crate::opening::open(dir, &opening)?;
        let runtime = crate::state::Runtime::open(repo.root());
        crate::host::attention(&repo, &self.engine, &runtime)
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
        let opening = self.opening()?;
        let repo = crate::opening::open(dir, &opening)?;
        let runtime = crate::state::Runtime::open(repo.root());
        crate::host::why(&repo, &self.engine, &runtime, path, line)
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
        let opening = self.opening()?;
        let folder = fair_project::Folder::read(&root.join("design"), &opening)?;
        let at = folder.at()?;
        Ok(self
            .engine
            .design_check()
            .run_all_programs(at, root, target_dir)?)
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
        let opening = self.opening()?;
        let folder = fair_project::Folder::read(&root.join("design"), &opening)?;
        let at = folder.at()?;
        Ok(self.engine.design_check().write_derived(at, out_dir)?)
    }
}

/// The design folder of the project whose folder is `project`.
fn design_dir_of(project: &Path) -> PathBuf {
    project.join(fair_base::RepoDir::from(&fair_base::FolderPath::top()).path_text())
}

/// The refusal of a design check from `dir` in the checkout whose top is `root`, which holds no design.
fn no_design(root: &Path, dir: &Path) -> Error {
    Error::from(CallRefused::NoDesign {
        looked: design_dir_of(root),
        given: Disk::real(dir),
    })
}

/// The nearest project that holds `dir` below `root`, the top of its checkout, with the folder of its design; `None` where `dir` lies in no project below the top.
///
/// # Errors
/// When a project does not read.
fn project_below(root: &Path, dir: &Path) -> Result<Option<(PathBuf, PathBuf)>, Error> {
    let given = Disk::real(dir);
    let top_design = design_dir_of(root);
    for project in given
        .ancestors()
        .take_while(|at| *at != root && !at.starts_with(&top_design))
    {
        if let Some(design_dir) = Folder::design_of(project)? {
            return Ok(Some((project.to_path_buf(), design_dir)));
        }
    }
    Ok(None)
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
    let Some((project, design_dir)) = project_below(root, dir)? else {
        return Ok(None);
    };
    let refused = || {
        Error::from(CallRefused::NestedProject {
            project,
            top: root.to_path_buf(),
        })
    };
    let result = design_check.folder(&design_dir, opening, call)?;
    result.ok_or_else(refused).map(Some)
}

/// A host starts as asked, or as its job ran, on the runtime `Jobs::launcher` gives for that mode.
impl Hosts for Jobs {
    fn check_below(
        &self,
        root: &Path,
        dir: &Path,
        call: &CheckCall,
    ) -> Result<Option<CheckReply>, fair_protocol::Error> {
        let opening = self.opening()?;
        // A checkout under the top, such as a worker's clone, is no project of it.
        match crate::opening::open(dir, &opening) {
            Ok(repo) if *repo.root() == *root => {}
            Ok(_) => return Ok(None),
            Err(err) if err.kind() == fair_base::Failure::NOT_FOUND => return Ok(None),
            Err(err) => return Err(err.into()),
        }
        let design_check = self.engine.design_check();
        let result = check_below(root, dir, call, &design_check, &opening)?;
        Ok(result.map(|result| CheckReply::Ran { run: None, result }))
    }

    fn start(
        &self,
        lock: HostLock,
        ask: StartAsk,
        paused: bool,
    ) -> Result<StartedHost, fair_protocol::Error> {
        let claim = lock.claim();
        let options = Options::production(paused);
        let (host, mode, deliverables) = Host::started(Arc::clone(&claim), self, options, ask)?;
        let socket = lock.serve(Arc::clone(&host) as Arc<dyn Service>);
        let after = host
            .events(calls::Events { since: None })
            .last()
            .map(fair_protocol::events::Event::id);
        host.poke();
        Ok(StartedHost {
            service: host,
            mode,
            deliverables,
            socket,
            after,
        })
    }
}
