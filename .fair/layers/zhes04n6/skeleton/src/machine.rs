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
        todo!()
    }

    #[cfg(test)]
    fn words(&self) -> Vec<&str> {
        todo!()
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
    todo!()
}

/// The settings of a machine whose file sets none.
fn defaults() -> Machine {
    todo!()
}

/// What a machine whose file sets none sets for checks.
impl Default for CheckLimits {
    fn default() -> CheckLimits {
        todo!()
    }
}

impl CheckLimits {
    /// The most checks that run at once.
    #[must_use]
    pub fn concurrency(&self) -> NonZeroUsize {
        todo!()
    }

    /// The command every check runs under, its words in order; none for no wrapper.
    #[must_use]
    pub fn wrapper(&self) -> &[String] {
        todo!()
    }

    /// The environment every check gets.
    #[must_use]
    pub fn env(&self) -> &[(String, String)] {
        todo!()
    }

    /// How long one check may run.
    #[must_use]
    pub fn timeout(&self) -> Duration {
        todo!()
    }

    /// The most bytes a shared build target holds before a check empties it.
    #[must_use]
    pub fn target_cap(&self) -> u64 {
        todo!()
    }
}

/// The settings the file `written` gives.
fn parse(written: LinedToml<Written>) -> Result<Machine, ProjectError> {
    todo!()
}

/// The file, in the runtime folder.
fn local() -> RepoPath {
    todo!()
}

impl Machine {
    /// The settings of the checkout `root`, else of the main checkout `main`, else the defaults; a new job worktree has no settings of its own.
    ///
    /// # Errors
    /// The file does not read as TOML of these keys.
    pub fn read(root: &Path, main: &Path) -> Result<Machine, ProjectError> {
        todo!()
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
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fair_form::Whole;
    use fair_os::{Scratch, WholeFile as _};

    fn write_toml(path: &Path, body: &str) {
        todo!()
    }

    #[test]
    fn orchestrator_falls_back_from_checkout_to_main_to_user_config_and_honors_empty_opt_out() {
        todo!()
    }

    #[test]
    fn user_config_rejects_machine_limit_keys_and_reports_real_path() {
        todo!()
    }
}
