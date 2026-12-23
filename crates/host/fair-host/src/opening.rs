//! What the host opens a repository or a design folder with: the language
//! over the engine's kinds, and what git access is given for the host, the
//! runtime's folders among the folders it leaves out. The one module that
//! opens a repository.

use std::path::Path;
use std::time::Duration;

use fair_base::RepoDir;
use fair_lang::Kinds;
use fair_project::{EnvMark, GitCaller, Identity, Opening, Repository};

use crate::Error;

/// The environment variable every git run of the host's carries, so `commit` refuses inside a hook of the host's own git.
pub(crate) const GIT_MARK: &str = "FAIRBANKS_HOST_GIT";

/// The identity the host's fixed commits, a tooled view among them, are written by.
const IDENTITY: Identity = fair_base::fixed!(Identity, "fairbanks <fairbanks@localhost>");

/// How long one run of the git binary may take before its process group is killed.
const GIT_BOUND: Duration = Duration::from_mins(10);

/// The opening of a repository whose runtime writes `folders` under its main root, read over the language loaded over `kinds`.
///
/// # Errors
/// A folder is no plain relative path, or the language does not load.
pub(crate) fn opening(kinds: Kinds, folders: &[RepoDir]) -> Result<Opening, Error> {
    let caller = GitCaller {
        mark: fair_base::fixed!(EnvMark, GIT_MARK),
        identity: IDENTITY,
        leaves_out: folders.to_vec(),
        bound: GIT_BOUND,
    };
    Ok(Opening::over(kinds, caller)?)
}

/// The repository of the checkout that holds `dir`, for a read with no host: the one place the host opens a repository.
///
/// # Errors
/// When no repository holds `dir`, or git fails.
pub(crate) fn open(dir: &Path, opening: &Opening) -> Result<Repository, Error> {
    Ok(Repository::open(dir, opening)?)
}

/// The repository of the checkout `claim` holds, started for its host: the one place a host's repository is opened.
///
/// # Errors
/// When git or a write fails, the design refuses the layout it asks for, or the checkout's own edits do not merge with the job's design.
pub(crate) fn start(
    claim: &fair_project::Claim,
    opening: &Opening,
) -> Result<fair_project::Started, Error> {
    Ok(Repository::start(claim, opening)?)
}
