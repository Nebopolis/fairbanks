//! A merge driver: what git runs, by its config, to merge each file whose attributes name it.

use std::path::Path;

use fair_base::RepoPath;

use crate::run::run_in;
use crate::{GitCaller, GitError};

/// A merge driver as git's config states it.
#[derive(Clone, Copy, Debug)]
pub struct MergeDriver {
    /// The name that `.gitattributes` gives it.
    pub name: &'static str,
    /// What git tells a person it does.
    pub title: &'static str,
    /// The line git hands to a shell, with git's own placeholders for the files.
    pub command: &'static str,
}

impl MergeDriver {
    /// Whether the attributes of `file`, a path from the folder `dir`, name it.
    ///
    /// # Errors
    /// When git fails.
    pub fn is_named(
        &self,
        dir: &Path,
        file: &RepoPath,
        caller: &GitCaller,
    ) -> Result<bool, GitError> {
        let asked = ["check-attr", "merge", "--", file.as_str()];
        let said = run_in(dir, caller, &asked)?.to_string();
        Ok(said.trim_end() == format!("{file}: merge: {}", self.name))
    }

    /// Whether git's config for the repository at `dir` states a command for it, whoever wrote it.
    ///
    /// # Errors
    /// When git fails.
    pub fn is_set(&self, dir: &Path, caller: &GitCaller) -> Result<bool, GitError> {
        let key = self.key("driver");
        let said = run_in(dir, caller, &["config", "--get", "--default", "", &key])?;
        Ok(!said.to_string().trim().is_empty())
    }

    /// Writes it to the config that every checkout of the repository at `dir` shares.
    ///
    /// A merge of two merge bases takes their common ancestor's file, as git does for a file it cannot merge, so no conflict marker reaches the base of a merge.
    ///
    /// # Errors
    /// When git fails, as where the config cannot be written.
    pub fn set(&self, dir: &Path, caller: &GitCaller) -> Result<(), GitError> {
        for (key, value) in [
            ("name", self.title),
            ("recursive", "binary"),
            // The command comes last, since git takes the driver as set once it is there.
            ("driver", self.command),
        ] {
            run_in(dir, caller, &["config", "--local", &self.key(key), value])?;
        }
        Ok(())
    }

    fn key(&self, key: &str) -> String {
        format!("merge.{}.{key}", self.name)
    }
}
