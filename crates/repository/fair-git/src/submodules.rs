//! A repository that holds others as submodules, made on disk: what another
//! repository offers to be one, its start, its submodules and its commits.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use fair_base::{BranchName, CommitId, RepoPath};
use fair_form::{Fault, Format, Raw};

use crate::run::run_in;
use crate::store::{failed, gix_id};
use crate::{Cause, Git, GitCaller, GitError, RefName};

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

/// A value of git's config as text, such as an address or a path.
struct Value(String);

impl Format for Value {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<Value, Fault> {
        Ok(Value(raw.text()?.to_owned()))
    }
}

/// The text `bytes` spell, where they are text.
fn text_of(bytes: &[u8]) -> Option<String> {
    Value::read_bytes(bytes).ok().map(|Value(text)| text)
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
pub struct Module {
    /// Where it lies in the repository.
    pub path: RepoPath,
    /// Its address.
    pub address: String,
}

/// A `.gitmodules` file.
struct Modules(gix::submodule::File);

impl Format for Modules {
    type Fault = Fault;

    fn read(raw: Raw<'_>) -> Result<Modules, Fault> {
        let config = gix::config::File::default();
        gix::submodule::File::from_bytes(raw.bytes(), None, &config)
            .map(Modules)
            .map_err(|_| Fault::misspelled("it is no .gitmodules file"))
    }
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
        let repo = self.local();
        let config = repo.config_snapshot();
        let origin = (config.string("remote.origin.url"))
            .and_then(|url| text_of(url.as_ref()))
            .unwrap_or_default();
        // A relative path is one from the repository, which leads nowhere from another.
        let relative = !origin.contains(':') && !Path::new(&origin).is_absolute();
        let address = if origin.is_empty() {
            root.display().to_string()
        } else if relative {
            root.join(&origin).display().to_string()
        } else {
            origin
        };
        let made = (repo.find_commit(gix_id(&commit)))
            .map_err(failed("read the landed commit"))?
            .time()
            .map_err(failed("read the landed commit"))?;
        let date = made
            .format(gix::date::time::format::SHORT)
            .map_err(failed("date the landed commit"))?;
        Ok(Some(Landed {
            store: self.common_dir(),
            address,
            commit,
            date,
        }))
    }

    /// The git directory this repository borrows its objects from, as the clone [`add_submodule`] makes does from its source; `None` where it borrows from none.
    #[must_use]
    pub fn borrows_from(&self) -> Option<PathBuf> {
        let alternates = self.common_dir().join("objects/info/alternates");
        let read = fair_os::Disk::read::<Alternates>(&alternates).ok()?;
        let Alternates(objects) = read.present().ok()??;
        objects.parent().map(Path::to_path_buf)
    }

    /// How many commits `to` holds that HEAD does not; `None` before the first commit, or where this repository holds no `to`.
    ///
    /// # Errors
    /// When git fails.
    pub fn past_head(&self, to: &CommitId) -> Result<Option<usize>, GitError> {
        let Some(head) = self.head()?.commit else {
            return Ok(None);
        };
        if !self.has(to) {
            return Ok(None);
        }
        let repo = self.local();
        let walk = (repo.rev_walk([gix_id(to)]))
            .with_hidden([gix_id(&head)])
            .all()
            .map_err(failed("walk to the landed commit"))?;
        let mut count = 0;
        for step in walk {
            step.map_err(failed("walk to the landed commit"))?;
            count += 1;
        }
        Ok(Some(count))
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

/// Each submodule `.gitmodules` of the checkout at `dir` states, by its path; none where it has no such file.
///
/// # Errors
/// When the file does not read.
pub fn modules(dir: &Path) -> Result<Vec<Module>, GitError> {
    let file = dir.join(".gitmodules");
    let unread = |kind| {
        GitError(Cause::Io {
            path: file.clone(),
            kind,
        })
    };
    let read = fair_os::Disk::read::<Modules>(&file).map_err(|err| unread(err.kind()))?;
    let read = read
        .present()
        .map_err(|_| unread(std::io::ErrorKind::InvalidData))?;
    let Some(Modules(modules)) = read else {
        return Ok(Vec::new());
    };
    let mut found = Vec::new();
    for name in modules.names() {
        let path = (modules.path(name)).map_err(failed("read .gitmodules"))?;
        let path = text_of(path.as_ref()).and_then(|path| path.parse::<RepoPath>().ok());
        let url = (modules.config()).string_by("submodule", Some(name), "url");
        let address = url.and_then(|url| text_of(url.as_ref()));
        match (path, address) {
            (Some(path), Some(address)) => found.push(Module { path, address }),
            _ => return Err(unread(std::io::ErrorKind::InvalidData)),
        }
    }
    found.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(found)
}
