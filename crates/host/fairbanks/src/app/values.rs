use std::num::NonZeroUsize;

use fair_base::{JobHash, NamedPath, RepoDir, RepoPath, Word as _};

/// A line as `FILE:LINE`, with lines from 1.
pub(crate) fn file_line(target: &str) -> Result<(RepoPath, NonZeroUsize), String> {
    let (path, line) = (target.rsplit_once(':')).ok_or("give the line as FILE:LINE")?;
    let path = repo_file(path)?;
    let line = line
        .parse::<NonZeroUsize>()
        .map_err(|_| "a line counts from 1")?;
    Ok((path, line))
}

/// A folder of the repository, from its top.
pub(crate) fn repo_dir(path: &str) -> Result<RepoDir, String> {
    (RepoDir::TOP.resolve(path)).map_err(|why| format!("{path} {}", why.word()))
}

/// A file of the repository, from its top.
pub(crate) fn repo_file(path: &str) -> Result<RepoPath, String> {
    path.parse()
        .map_err(|_| format!("{path} is no path of the repository"))
}

/// A repository path, as `commit` names a local file.
pub(crate) fn named_file(path: &str) -> Result<NamedPath, String> {
    repo_file(path).map(NamedPath::from)
}

/// A job's hash: eight hex digits.
pub(crate) fn job_hash(word: &str) -> Result<JobHash, String> {
    word.parse()
        .map_err(|_| format!("{word} is no job hash: eight hex digits"))
}
