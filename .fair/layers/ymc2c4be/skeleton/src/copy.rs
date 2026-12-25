//! A scratch workspace: a copy of the workspace, so a patch, a build and a test write only into
//! the copy. It sits in a slot kept between runs, so the slot's build serves the next run of the
//! same crates.

use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use fair_os::{
    Disk, End, FileLock, FileStream, Places, Processes, Run, Runner as _, Stop, WholeFile as _,
};

/// The slots one set of crates keeps: no more runs of it build at once.
const SLOTS: usize = 8;

/// How long a run waits on one slot before it tries the others again.
const SLOT_WAIT: Duration = Duration::from_secs(1);

/// The workspace a run copies: its top, the environment each of the run's cargo commands gets, and what stops the run.
#[derive(Clone, Copy, Debug)]
pub struct Workspace<'a> {
    top: &'a Path,
    env: &'a [(String, String)],
    stop: Option<&'a Stop>,
}

impl<'a> Workspace<'a> {
    /// The workspace at `top`, whose cargo commands get this process's own environment.
    #[must_use]
    pub fn at(top: &'a Path) -> Workspace<'a> {
        todo!()
    }

    /// The workspace with `env` set for each of its cargo commands, over this process's own. What
    /// a run sets itself, such as its target folder, wins over `env`.
    #[must_use]
    pub fn with_env(self, env: &'a [(String, String)]) -> Workspace<'a> {
        todo!()
    }

    /// The workspace whose runs end when `stop` stops, while they wait for a slot or build in one.
    #[must_use]
    pub fn stopped_by(self, stop: &'a Stop) -> Workspace<'a> {
        todo!()
    }

    /// The environment each of its cargo commands is given.
    pub(crate) fn env(self) -> &'a [(String, String)] {
        todo!()
    }

    pub(crate) fn top(self) -> &'a Path {
        todo!()
    }
}

/// The scratch workspace of one run, in a slot of its crates it holds until it is dropped. The
/// slot keeps its build, `target` beside the copy, for the next run from the same workspace: the
/// copy sits at the same path every run, so cargo rebuilds only what changed. A run from another
/// workspace starts the build over.
pub(crate) struct ScratchWorkspace {
    slot: PathBuf,
    root: PathBuf,
    env: Vec<(String, String)>,
    stop: Stop,
    _held: FileLock,
}

impl ScratchWorkspace {
    /// Mirrors `workspace` in a slot of `crates`, folders relative to it, under the temp folder,
    /// so what a run writes beside its crates stays in the slot. Each of `crates` is copied anew,
    /// and the rest is written only where the slot's last copy differs. A crate at the
    /// workspace's top copies the whole workspace anew.
    pub(crate) fn new(
        workspace: Workspace<'_>,
        crates: &BTreeSet<PathBuf>,
    ) -> Result<ScratchWorkspace, String> {
        todo!()
    }

    /// The copy's top, which stands for the workspace's.
    pub(crate) fn root(&self) -> &Path {
        todo!()
    }

    /// A cargo command with the workspace's environment.
    pub(crate) fn cargo(&self) -> Command {
        todo!()
    }

    /// Runs `command` to `bound`, or until the run is stopped; why it did not start, if it did not.
    pub(crate) fn wait(&self, command: Command, bound: Duration) -> Result<End, String> {
        todo!()
    }

    /// The value the workspace is given for `key`, the last where it is given several.
    pub(crate) fn env(&self, key: &str) -> Option<&str> {
        todo!()
    }

    /// The slot's own folder beside the copy, for its build and its patch.
    pub(crate) fn beside(&self, name: &str) -> PathBuf {
        todo!()
    }

    /// A secondary build cache folder inside this slot, invalidated alongside `target` when
    /// another workspace takes the slot.
    pub(crate) fn cache_dir(&self, name: &str) -> PathBuf {
        todo!()
    }
}

/// A cargo command with `env` over this process's own environment: the one way this crate makes one.
pub(crate) fn cargo_with(env: &[(String, String)]) -> Command {
    todo!()
}

/// The first slot of `pool` no other run holds, and its lock; waits while every slot is held, until `stop` stops.
fn take_slot(pool: &Path, stop: &Stop) -> Result<(PathBuf, FileLock), String> {
    todo!()
}

/// `path`, a folder under the workspace, with its `.` steps left out: empty for the workspace's
/// top; none where it is not relative or steps up.
pub(crate) fn below(path: &Path) -> Option<PathBuf> {
    todo!()
}

/// Whether the folder at `path` is left out of a copy: git's own, or a crate's build output.
fn left_out(path: &Path) -> bool {
    todo!()
}

/// Makes the folder `to` hold what `from`, at `at` under the workspace, holds: each of `crates`
/// copied anew, so cargo builds it again, and any other file written only where it differs, so
/// what cargo built of it stays good.
fn mirror(from: &Path, to: &Path, at: &Path, crates: &BTreeSet<PathBuf>) -> Result<(), String> {
    todo!()
}

/// Where the link at `path` leads; none where no link is there.
fn link_at(path: &Path) -> Result<Option<PathBuf>, String> {
    todo!()
}

/// Removes what is at `path`, a link and not what it leads to.
fn clear(path: &Path) -> Result<(), String> {
    todo!()
}

/// Whether a file at `copy` holds what the one at `path` holds, under the same mode.
fn is_same_file(path: &Path, copy: &Path) -> Result<bool, String> {
    todo!()
}

fn copy_tree(from: &Path, to: &Path) -> Result<(), String> {
    todo!()
}

fn copy_file(from: &Path, to: &Path) -> Result<(), String> {
    todo!()
}

fn make_dir(path: &Path) -> Result<(), String> {
    todo!()
}

fn list(path: &Path) -> Result<Vec<fair_os::Entry>, String> {
    todo!()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};

    use fair_form::Whole;
    use fair_os::{Disk, Scratch, Stop, WholeFile as _};

    use super::{ScratchWorkspace, Workspace};

    /// A workspace holding the crate `name`, a manifest alone.
    fn workspace(name: &str) -> Scratch {
        todo!()
    }

    /// A crate's name no other run of these tests takes, so no other run holds its slots.
    fn unique(workspace: &Path) -> String {
        todo!()
    }

    /// Writes a stand-in for a build into the slot of `run`.
    fn build(run: &ScratchWorkspace) -> PathBuf {
        todo!()
    }

    #[test]
    fn a_run_of_the_same_crates_finds_the_last_ones_build_in_its_slot_and_two_at_once_hold_two() {
        todo!()
    }

    #[test]
    fn a_run_that_waits_for_a_slot_ends_when_it_is_stopped() {
        todo!()
    }

    #[test]
    fn a_run_from_another_workspace_starts_its_slots_build_over() {
        todo!()
    }
}
