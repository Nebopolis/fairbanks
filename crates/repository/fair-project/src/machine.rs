//! This machine's settings for a project, read from `local.toml` in the
//! runtime folder into their types by the TOML reader. A key left out keeps
//! its default.

use std::collections::BTreeMap;
use std::num::{NonZeroU64, NonZeroUsize};
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use serde::Deserialize;
use toml::Spanned;

use crate::error::io;
use crate::settings::LinedToml;
use crate::{CheckLimits, Machine, ProjectError, ProjectFailed, RuntimeDir, SettingFault};
use fair_base::RepoPath;
use fair_os::Disk;

/// The file's name in the runtime folder.
pub(crate) const LOCAL: &str = "local.toml";

/// A GiB, the unit of `target_cap_gib`.
const GIB: u64 = 1 << 30;

/// Validated external orchestrator command read from `local.toml`: a non-blank program name and its fixed arguments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrchestratorCommand {
    program: String,
    args: Vec<String>,
}

impl OrchestratorCommand {
    /// Builds a [`Command`] invoking this orchestrator with `root` appended as the final argument.
    #[must_use]
    pub fn command(&self, root: &Path) -> Command {
        let mut command = Command::new(&self.program);
        command.args(&self.args).arg(root.as_os_str());
        command
    }

    #[cfg(test)]
    fn words(&self) -> Vec<&str> {
        std::iter::once(self.program.as_str())
            .chain(self.args.iter().map(String::as_str))
            .collect()
    }
}

/// The checkout-level `local.toml` file as it is written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    worker_cap: Option<NonZeroUsize>,
    check_concurrency: Option<NonZeroUsize>,
    check_timeout_secs: Option<NonZeroU64>,
    target_cap_gib: Option<NonZeroU64>,
    check_wrapper: Option<Vec<String>>,
    #[serde(default)]
    cache_env: BTreeMap<String, String>,
    orchestrator: Option<Spanned<Vec<String>>>,
}

/// The user-level `<config>/local.toml` file, which accepts only `orchestrator`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UserWritten {
    orchestrator: Option<Spanned<Vec<String>>>,
}

/// Parsed outcome of a `local.toml` file's `orchestrator` setting.
enum OrchestratorEntry {
    /// Key was not set in this file; fall back to wider scopes.
    Absent,
    /// Key was set to `[]`; disable fallback to wider scopes.
    Disabled,
    /// Key named a valid command.
    Set(OrchestratorCommand),
}

/// Validates a parsed `orchestrator` setting.
fn validate_orchestrator(
    raw: Option<Spanned<Vec<String>>>,
    line_at: impl FnOnce(Option<std::ops::Range<usize>>) -> Option<usize>,
    on_empty: impl FnOnce(Option<usize>) -> ProjectError,
) -> Result<OrchestratorEntry, ProjectError> {
    let Some(spanned) = raw else {
        return Ok(OrchestratorEntry::Absent);
    };
    let span = spanned.span();
    let mut words = spanned.into_inner().into_iter();
    let Some(program) = words.next() else {
        return Ok(OrchestratorEntry::Disabled);
    };
    if program.trim().is_empty() {
        return Err(on_empty(line_at(Some(span))));
    }
    Ok(OrchestratorEntry::Set(OrchestratorCommand {
        program,
        args: words.collect(),
    }))
}

/// The settings of a machine whose file sets none.
fn defaults() -> Machine {
    Machine {
        worker_cap: NonZeroUsize::MIN.saturating_add(3),
        checks: CheckLimits::default(),
    }
}

/// What a machine whose file sets none sets for checks.
impl Default for CheckLimits {
    fn default() -> CheckLimits {
        CheckLimits {
            concurrency: NonZeroUsize::MIN.saturating_add(1),
            wrapper: Vec::new(),
            env: Vec::new(),
            timeout: Duration::from_mins(20),
            target_cap: 20 * GIB,
        }
    }
}

impl CheckLimits {
    /// The most checks that run at once.
    #[must_use]
    pub fn concurrency(&self) -> NonZeroUsize {
        self.concurrency
    }

    /// The command every check runs under, its words in order; none for no wrapper.
    #[must_use]
    pub fn wrapper(&self) -> &[String] {
        &self.wrapper
    }

    /// The environment every check gets.
    #[must_use]
    pub fn env(&self) -> &[(String, String)] {
        &self.env
    }

    /// How long one check may run.
    #[must_use]
    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    /// The most bytes a shared build target holds before a check empties it.
    #[must_use]
    pub fn target_cap(&self) -> u64 {
        self.target_cap
    }
}

/// The settings the file `written` gives.
fn parse(written: LinedToml<Written>) -> Result<Machine, ProjectError> {
    let file = local();
    let (written, line_at) = written.parts();
    validate_orchestrator(written.orchestrator, line_at, |line| {
        ProjectError(ProjectFailed::Settings {
            file: file.clone(),
            line,
            why: Box::new(SettingFault::EmptyOrchestrator),
        })
    })?;
    let (defaults, limits) = (defaults(), CheckLimits::default());
    let target_cap = match written.target_cap_gib {
        Some(gib) => gib.get().checked_mul(GIB).ok_or_else(|| {
            ProjectError(ProjectFailed::Settings {
                file,
                line: None,
                why: Box::new(SettingFault::TooLarge {
                    key: "target_cap_gib",
                    gib: gib.get(),
                }),
            })
        })?,
        None => limits.target_cap,
    };
    Ok(Machine {
        worker_cap: written.worker_cap.unwrap_or(defaults.worker_cap),
        checks: CheckLimits {
            concurrency: (written.check_concurrency).unwrap_or(limits.concurrency),
            wrapper: written.check_wrapper.unwrap_or(limits.wrapper),
            env: written.cache_env.into_iter().collect(),
            timeout: (written.check_timeout_secs)
                .map_or(limits.timeout, |secs| Duration::from_secs(secs.get())),
            target_cap,
        },
    })
}

/// The file, in the runtime folder.
fn local() -> RepoPath {
    RuntimeDir::at_root().join(&fair_base::fixed!(RepoPath, LOCAL))
}

impl Machine {
    /// The settings of the checkout `root`, else of the main checkout `main`, else the defaults; a new job worktree has no settings of its own.
    ///
    /// # Errors
    /// The file does not read as TOML of these keys.
    pub fn read(root: &Path, main: &Path) -> Result<Machine, ProjectError> {
        let file = local();
        for dir in [root, main] {
            let path = dir.join(file.as_str());
            if let Some(written) = Disk::read::<LinedToml<Written>>(&path)
                .map_err(|err| io(&path, &err))?
                .present()
                .map_err(|why| why.refused(file.clone()))?
            {
                return parse(written);
            }
        }
        Ok(defaults())
    }

    /// The external orchestrator command configured for `root`, checking `<root>/.fairbanks/local.toml`,
    /// `<main>/.fairbanks/local.toml` (when different), and `<user_config>/local.toml` in order.
    /// An empty `orchestrator = []` in a narrower scope disables fallback to wider scopes.
    ///
    /// # Errors
    /// A checked settings file does not read as TOML of its allowed keys, or starts with an empty program name.
    pub fn orchestrator(
        root: &Path,
        main: &Path,
        user_config: Option<&Path>,
    ) -> Result<Option<OrchestratorCommand>, ProjectError> {
        let project_file = local();
        let mut repo_dirs = vec![root];
        if main != root {
            repo_dirs.push(main);
        }
        for dir in repo_dirs {
            let path = dir.join(project_file.as_str());
            let Some(written) = Disk::read::<LinedToml<Written>>(&path)
                .map_err(|err| io(&path, &err))?
                .present()
                .map_err(|why| why.refused(project_file.clone()))?
            else {
                continue;
            };
            let (written, line_at) = written.parts();
            match validate_orchestrator(written.orchestrator, line_at, |line| {
                ProjectError(ProjectFailed::Settings {
                    file: project_file.clone(),
                    line,
                    why: Box::new(SettingFault::EmptyOrchestrator),
                })
            })? {
                OrchestratorEntry::Absent => {}
                OrchestratorEntry::Disabled => return Ok(None),
                OrchestratorEntry::Set(command) => return Ok(Some(command)),
            }
        }
        if let Some(dir) = user_config {
            let path = dir.join(LOCAL);
            if let Some(written) = Disk::read::<LinedToml<UserWritten>>(&path)
                .map_err(|err| io(&path, &err))?
                .present()
                .map_err(|why| why.refused_path(path.clone()))?
            {
                let (written, line_at) = written.parts();
                match validate_orchestrator(written.orchestrator, line_at, |line| {
                    ProjectError(ProjectFailed::UserSettings {
                        path: path.clone(),
                        line,
                        why: Box::new(SettingFault::EmptyOrchestrator),
                    })
                })? {
                    OrchestratorEntry::Absent | OrchestratorEntry::Disabled => {}
                    OrchestratorEntry::Set(command) => return Ok(Some(command)),
                }
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fair_form::Whole;
    use fair_os::{Scratch, WholeFile as _};

    fn write_toml(path: &Path, body: &str) {
        if let Some(parent) = path.parent() {
            Disk::make_dir(parent).unwrap();
        }
        path.write_whole(&Whole(body.to_owned())).unwrap();
    }

    #[test]
    fn orchestrator_falls_back_from_checkout_to_main_to_user_config_and_honors_empty_opt_out() {
        let scratch = Scratch::new().unwrap();
        let root = scratch.path().join("worktree");
        let main = scratch.path().join("main");
        let user = scratch.path().join("config");
        Disk::make_dir(&root).unwrap();
        Disk::make_dir(&main).unwrap();
        Disk::make_dir(&user).unwrap();

        assert_eq!(
            Machine::orchestrator(&root, &main, Some(&user)).unwrap(),
            None
        );

        write_toml(
            &user.join("local.toml"),
            "orchestrator = [\"user-orch\", \"ensure\"]\n",
        );
        // A repo local.toml setting unrelated keys still inherits user orchestrator.
        write_toml(&root.join(".fairbanks/local.toml"), "worker_cap = 2\n");
        let found = Machine::orchestrator(&root, &main, Some(&user))
            .unwrap()
            .unwrap();
        assert_eq!(found.words(), vec!["user-orch", "ensure"]);

        // Main checkout overrides user config.
        write_toml(
            &main.join(".fairbanks/local.toml"),
            "orchestrator = [\"main-orch\"]\n",
        );
        let found = Machine::orchestrator(&root, &main, Some(&user))
            .unwrap()
            .unwrap();
        assert_eq!(found.words(), vec!["main-orch"]);

        // Worktree empty list explicitly opts out of main and user config.
        write_toml(&root.join(".fairbanks/local.toml"), "orchestrator = []\n");
        assert_eq!(
            Machine::orchestrator(&root, &main, Some(&user)).unwrap(),
            None
        );

        // Blank program name is rejected with its line number by both orchestrator() and read().
        write_toml(
            &root.join(".fairbanks/local.toml"),
            "worker_cap = 2\norchestrator = [\"   \"]\n",
        );
        let err = Machine::orchestrator(&root, &main, Some(&user)).unwrap_err();
        assert!(err.to_string().contains(":2:"), "{err}");
        let read_err = Machine::read(&root, &main).unwrap_err();
        assert!(read_err.to_string().contains(":2:"), "{read_err}");
    }

    #[test]
    fn user_config_rejects_machine_limit_keys_and_reports_real_path() {
        let scratch = Scratch::new().unwrap();
        let root = scratch.path().join("worktree");
        let user = scratch.path().join("config");
        Disk::make_dir(&root).unwrap();
        Disk::make_dir(&user).unwrap();

        let user_file = user.join("local.toml");
        write_toml(&user_file, "worker_cap = 2\n");
        let err = Machine::orchestrator(&root, &root, Some(&user)).unwrap_err();
        assert_eq!(err.file(), None);
        assert!(
            err.to_string().contains(&user_file.display().to_string()),
            "{err}"
        );

        write_toml(&user_file, "# comment\norchestrator = [\"  \"]\n");
        let err = Machine::orchestrator(&root, &root, Some(&user)).unwrap_err();
        assert_eq!(err.file(), None);
        assert!(
            err.to_string()
                .contains(&format!("{}:2:", user_file.display())),
            "{err}"
        );
    }
}
