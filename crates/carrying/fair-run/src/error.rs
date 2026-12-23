use std::path::PathBuf;

use fair_lang::{CheckName, LayerName};
use fair_layer::LayerError;
use fair_layer::engine::StageKey;
use fair_project::ProjectError;

use fair_base::NoVerdict;

/// Every error fair-run returns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunError(pub(crate) RunFault);

/// Why the checks failed. Only this crate makes these cases, and the error reads them through its own methods.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RunFault {
    /// The repository failed.
    Project(ProjectError),
    /// A layer failed while the design check read it, with the layer.
    Layer(LayerName, LayerError),
    /// A target derive failed while writing derived files, with the derive's name.
    #[cfg(feature = "testing")]
    Derived(fair_layer::DeriveName, LayerError),
    /// A file or directory of the pool did not read or write.
    Io {
        /// The file or directory.
        path: PathBuf,
        /// What went wrong.
        kind: std::io::ErrorKind,
    },
    /// An operating system call or program launch failed.
    System(fair_os::OsError),
    /// A command run in a slot ran past its bound and was stopped.
    SlotTimedOut,
    /// The pool was stopped, so nothing more runs in it.
    Stopped,
    /// The tree declares no check of the asked name, and declares these.
    NoSuchCheck(CheckName, Vec<CheckName>),
    /// The tree's design does not read, so it declares no check; its design check says why.
    Unread,
    /// The tree's design declares no stage of the asked run.
    NoSuchRun(StageKey),
    /// The design check of a commit gave no verdict.
    NoVerdict(NoVerdict),
    /// A declared check has been running far past its usual time.
    Stuck {
        /// The check.
        check: CheckName,
        /// How many seconds it has been running.
        running_secs: u64,
        /// How many seconds it usually takes.
        usual_secs: u64,
    },
}

macro_rules! define_run_error {
    ($($extra:tt)*) => {
        fair_base::error!(RunError(RunFault): fair_lang::FindingCites {
            RunFault::Project(error) => [source(error)],
            RunFault::Layer(layer, error) => ["layer ", cite(layer), ": ", source(error)],
            $($extra)*
            RunFault::Io { path, kind } => [text(path.display()), ": ", text(kind)],
            RunFault::System(error) => [source(error)],
            RunFault::SlotTimedOut => ["the command ran past its bound"],
            RunFault::Stopped => ["the check pool is stopping"],
            RunFault::NoSuchCheck(check, declared) if declared.is_empty() => [
                "the tree declares no check ", cite(check), ". It declares none",
            ],
            RunFault::NoSuchCheck(check, declared) => [
                "the tree declares no check ", cite(check), ". It declares ",
                each(declared, ", ", |name| [cite(name)]),
            ],
            RunFault::Unread => [
                "the tree's design does not read, so it declares no check. Its design check says why",
            ],
            RunFault::NoSuchRun(stage) => ["the tree's design declares no stage ", text(stage)],
            RunFault::NoVerdict(why) => ["the design check gave no verdict: ", text(why)],
            RunFault::Stuck {
                check,
                running_secs,
                usual_secs,
            } => [
                "check ", cite(check), " has been running for ", text(running_secs),
                "s, far past its usual ", text(usual_secs), "s",
            ],
        });
    };
}

#[cfg(feature = "testing")]
define_run_error!(RunFault::Derived(name, error) => ["derive ", text(name), ": ", source(error)],);
#[cfg(not(feature = "testing"))]
define_run_error!();

/// A refused check is the caller's to fix, a layer's or the project's failure is as theirs is, and any other failure of the checks is git's.
impl fair_base::Fails for RunError {
    fn failure(&self) -> fair_base::Failure {
        match &self.0 {
            RunFault::NoSuchCheck(..) | RunFault::Unread | RunFault::NoSuchRun(_) => {
                fair_base::Failure::INVALID
            }
            RunFault::Layer(_, error) => error.failure(),
            #[cfg(feature = "testing")]
            RunFault::Derived(_, error) => error.failure(),
            RunFault::Project(error) => error.failure(),
            RunFault::Io { .. }
            | RunFault::System(_)
            | RunFault::SlotTimedOut
            | RunFault::Stopped
            | RunFault::NoVerdict(_)
            | RunFault::Stuck { .. } => fair_base::Failure::GIT,
        }
    }
}

impl RunError {
    /// The repository file the failure names, if any.
    pub(crate) fn file(&self) -> Option<&fair_base::RepoPath> {
        match &self.0 {
            RunFault::Project(error) => error.file(),
            RunFault::Layer(_, error) => error.file(),
            #[cfg(feature = "testing")]
            RunFault::Derived(_, error) => error.file(),
            RunFault::Io { .. }
            | RunFault::System(_)
            | RunFault::SlotTimedOut
            | RunFault::Stopped
            | RunFault::NoSuchCheck(..)
            | RunFault::Unread
            | RunFault::NoSuchRun(_)
            | RunFault::NoVerdict(_)
            | RunFault::Stuck { .. } => None,
        }
    }
}

impl From<ProjectError> for RunError {
    fn from(error: ProjectError) -> RunError {
        RunError(RunFault::Project(error))
    }
}

impl From<fair_os::OsError> for RunError {
    fn from(error: fair_os::OsError) -> RunError {
        RunError(RunFault::System(error))
    }
}

/// The error of an io failure at `path`.
pub(crate) fn io(path: &std::path::Path) -> impl Fn(std::io::Error) -> RunError + '_ {
    move |error| {
        RunError(RunFault::Io {
            path: path.to_path_buf(),
            kind: error.kind(),
        })
    }
}
