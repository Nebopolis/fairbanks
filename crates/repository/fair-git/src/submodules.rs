//! A repository that holds others as submodules, made on disk: what another
//! repository offers to be one, its start, its submodules and its commits.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use fair_base::{BranchName, CommitId, RepoPath};
use fair_form::{Fault, Format, Raw};

use crate::run::run_in;
use crate::{Git, GitCaller, GitError, RefName};

/// What a repository offers to be another's submodule: its store, its address, and the commit that landed on it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Landed {
    /// The git directory every checkout of it shares.
    pub store: PathBuf,
    /// Origin's address, or where it has no origin the path of its main checkout.
    pub address: String,
    /// The commit origin's HEAD names, else the tip of its default branch, origin's copy before the local one.
    pub commit: CommitId,
    /// The day that commit was made, as `2026-01-31`.
    pub date: String,
}

impl Landed {
    /// The name of the repository: the last step of its address without `.git`.
    #[must_use]
    pub fn name(&self) -> &str {
        let address = self.address.trim_end_matches('/');
        let address = address.strip_suffix("/.git").unwrap_or(address);
        let address = address.strip_suffix(".git").unwrap_or(address);
        address.rsplit(['/', ':']).next().unwrap_or(address)
    }
}

/// The first object directory a repository's alternates file names.
struct Alternates(PathBuf);

impl Format for Alternates {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<Alternates, Fault> {
        let first = raw.text()?.lines().next().unwrap_or_default();
        Ok(Alternates(PathBuf::from(first)))
    }
}

/// A submodule as `.gitmodules` states it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Submodule {
    /// Where it lies in the repository.
    pub path: RepoPath,
    /// Its address.
    pub address: String,
}

/// What git printed, trimmed.
fn said<A: AsRef<OsStr> + ?Sized>(
    dir: &Path,
    caller: &GitCaller,
    args: &[&A],
) -> Result<String, GitError> {
    Ok(run_in(dir, caller, args)?.to_string().trim().to_owned())
}

impl Git {
    /// What this repository offers to be another's submodule, as this machine holds it; `None` before its default branch has a commit.
    ///
    /// # Errors
    /// When git fails.
    pub fn landed(&self) -> Result<Option<Landed>, GitError> {
        let root = self.main_checkout();
        let mut landed = None;
        for branch in &self.defaults().names {
            let copies = [
                RefName::remote("origin", branch),
                Some(RefName::branch(branch)),
            ];
            for name in copies.into_iter().flatten() {
                if landed.is_none() {
                    landed = self.ref_commit(&name)?;
                }
            }
        }
        let Some(commit) = landed else {
            return Ok(None);
        };
        let url = ["config", "--get", "--default", "", "remote.origin.url"];
        let origin = said(&root, &self.caller, &url)?;
        // A relative path is one from the repository, which leads nowhere from another.
        let relative = !origin.contains(':') && !Path::new(&origin).is_absolute();
        let address = if origin.is_empty() {
            root.display().to_string()
        } else if relative {
            root.join(&origin).display().to_string()
        } else {
            origin
        };
        let on = commit.to_string();
        let date = said(&root, &self.caller, &["log", "-1", "--format=%cs", &on])?;
        Ok(Some(Landed {
            store: self.common_dir(),
            address,
            commit,
            date,
        }))
    }

    /// The main checkout of the repository on this machine whose objects this one borrows, as the clone [`add_submodule`] makes does.
    #[must_use]
    pub fn lender(&self) -> Option<PathBuf> {
        let alternates = self.common_dir().join("objects/info/alternates");
        let read = fair_os::Disk::read::<Alternates>(&alternates).ok()?;
        let Alternates(objects) = read.present().ok()??;
        // Its objects are `<checkout>/.git/objects`.
        Some(objects.parent()?.parent()?.to_path_buf())
    }

    /// How many commits `to` holds that HEAD does not; `None` where this checkout's repository holds no `to`.
    ///
    /// # Errors
    /// When git fails.
    pub fn past_head(&self, to: &CommitId) -> Result<Option<usize>, GitError> {
        if !self.has(to) {
            return Ok(None);
        }
        let range = format!("HEAD..{to}");
        let count = said(&self.root, &self.caller, &["rev-list", "--count", &range])?;
        Ok(count.parse().ok())
    }
}

/// Makes the folder `dir` a repository on the branch `branch`.
///
/// # Errors
/// When git fails.
pub fn start_repository(
    dir: &Path,
    branch: &BranchName,
    caller: &GitCaller,
) -> Result<(), GitError> {
    let branch = branch.to_string();
    run_in(dir, caller, &["init", "--quiet", "-b", &branch])?;
    Ok(())
}

/// Adds `of` to the repository at `dir` as the submodule `path` at its landed commit, cloned from its store on this machine, so it needs no network.
///
/// # Errors
/// When git fails.
pub fn add_submodule(
    dir: &Path,
    path: &RepoPath,
    of: &Landed,
    caller: &GitCaller,
) -> Result<(), GitError> {
    let (at, on) = (path.as_str(), of.commit.to_string());
    let clone: [&OsStr; 6] = [
        "clone".as_ref(),
        "--quiet".as_ref(),
        "--shared".as_ref(),
        "--no-checkout".as_ref(),
        of.store.as_os_str(),
        at.as_ref(),
    ];
    run_in(dir, caller, &clone)?;
    run_in(
        dir,
        caller,
        &["-C", at, "checkout", "--quiet", "--detach", &on],
    )?;
    run_in(
        dir,
        caller,
        &["-C", at, "remote", "set-url", "origin", &of.address],
    )?;
    run_in(
        dir,
        caller,
        &["submodule", "--quiet", "add", &of.address, at],
    )?;
    run_in(dir, caller, &["submodule", "--quiet", "absorbgitdirs"])?;
    Ok(())
}

/// Commits everything the checkout at `dir` holds, ignored files aside.
///
/// # Errors
/// When git fails, as where its user has no name.
pub fn commit_everything(dir: &Path, message: &str, caller: &GitCaller) -> Result<(), GitError> {
    run_in(dir, caller, &["add", "--all"])?;
    run_in(dir, caller, &["commit", "--quiet", "-m", message])?;
    Ok(())
}

/// Each submodule `.gitmodules` of the checkout at `dir` states, by its path.
///
/// # Errors
/// When git fails.
pub fn submodules(dir: &Path, caller: &GitCaller) -> Result<Vec<Submodule>, GitError> {
    if !fair_os::Disk::is_file(&dir.join(".gitmodules")) {
        return Ok(Vec::new());
    }
    let mut paths = Vec::new();
    let listed = [
        "config",
        "--file",
        ".gitmodules",
        "--get-regexp",
        r"^submodule\..*\.path$",
    ];
    for line in said(dir, caller, &listed)?.lines() {
        let Some((key, path)) = line.split_once(' ') else {
            continue;
        };
        let Some(module) = key.strip_suffix(".path") else {
            continue;
        };
        let Ok(path) = path.parse::<RepoPath>() else {
            continue;
        };
        let url = format!("{module}.url");
        let asked = [
            "config",
            "--file",
            ".gitmodules",
            "--get",
            "--default",
            "",
            &url,
        ];
        paths.push(Submodule {
            path,
            address: said(dir, caller, &asked)?,
        });
    }
    paths.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(paths)
}
