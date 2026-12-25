use std::num::NonZeroUsize;

use fair_base::{JobHash, NamedPath, RepoDir, RepoPath, Word as _};

/// A line as `FILE:LINE`, with lines from 1.
pub(crate) fn file_line(target: &str) -> Result<(RepoPath, NonZeroUsize), String> {
    todo!()
}

/// A folder of the repository, from its top.
pub(crate) fn repo_dir(path: &str) -> Result<RepoDir, String> {
    todo!()
}

/// A file of the repository, from its top.
pub(crate) fn repo_file(path: &str) -> Result<RepoPath, String> {
    todo!()
}

/// A repository path, as `commit` names a local file.
pub(crate) fn named_file(path: &str) -> Result<NamedPath, String> {
    todo!()
}

/// A job's hash: eight hex digits.
pub(crate) fn job_hash(word: &str) -> Result<JobHash, String> {
    todo!()
}
