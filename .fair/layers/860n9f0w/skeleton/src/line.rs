//! The line for the shared build target: whose turn it is, and what the build that holds the target says of itself, so a build that waits can tell a holder that gets on with its work from one that does not.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use fair_os::{Disk, FileLock, Stop, WholeFile as _};
use serde::{Deserialize, Serialize};

use crate::error::RunFault;
use crate::{CheckId, RunError};

/// How long a build waits for a lock between looks at its stop and at what is ahead of it.
const LOCK_WAIT: Duration = Duration::from_secs(1);
/// How long a build that is not first in the line waits between looks at the places before its own.
const PLACE_WAIT: Duration = Duration::from_millis(50);
/// How many looks in a row, one each [`LOCK_WAIT`], find the target free before a build goes past a place ahead of it, whose process is then frozen: one that runs takes a free target at once.
const PASSED: usize = 3;
/// The lock under which a build takes the last place in the line.
const DOOR: &str = "door";

/// What the build that holds the shared target says of itself, written beside the target while it holds it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Holder {
    /// The checkout of the job that holds it.
    job: PathBuf,
    /// The check it is held for, none for a command the job runs for itself.
    check: Option<CheckId>,
    /// The number of the build, which no other build in the target has.
    build: u64,
    /// The step of the build under way.
    step: u32,
    /// How long that step may take.
    within: Duration,
}

impl std::fmt::Display for Holder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        todo!()
    }
}

/// What a waiting build finds ahead of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Ahead {
    /// What the holder says, none where it says nothing, as an older fairbanks does.
    holder: Option<Holder>,
    /// When the target's log was last written, which every build does, so one that says nothing still differs from the next.
    logged: Option<SystemTime>,
}

impl Ahead {
    /// What is ahead in the shared target at `target`, whose log is at `log`.
    pub(crate) fn read(target: &Path, log: &Path) -> Ahead {
        todo!()
    }

    /// How long the holder's step may take: what it says, or `unsaid`.
    pub(crate) fn within(&self, unsaid: Duration) -> Duration {
        todo!()
    }
}

impl std::fmt::Display for Ahead {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        todo!()
    }
}

/// How a build asks for the shared target.
pub(crate) struct Asks<'a> {
    /// The checkout of its job.
    pub(crate) job: &'a Path,
    /// The check it builds for, none for a command the job runs for itself.
    pub(crate) check: Option<CheckId>,
    /// How long it may take to set up once it holds the target.
    pub(crate) within: Duration,
    /// What ends its wait.
    pub(crate) stop: &'a Stop,
    /// What hears what is ahead of it, at least each [`LOCK_WAIT`], and at last that nothing is, as it holds the target.
    pub(crate) seen: &'a dyn Fn(Option<Ahead>),
}

/// What the holder of the shared target says of itself, shared between the build and the queue that looks at it; nothing once the target is let go.
#[derive(Clone)]
pub(crate) struct Word(Arc<Mutex<Option<(PathBuf, Holder)>>>);

impl Word {
    /// Says that the build goes on: to a step that may take `within`, or with none for as long again as its last.
    pub(crate) fn step(&self, within: Option<Duration>) {
        todo!()
    }

    /// Whether the build holds the target still.
    pub(crate) fn holds(&self) -> bool {
        todo!()
    }

    /// Writes what it says once `change` made it anew. A build whose word cannot be written still builds, and is waited for as one that says nothing.
    fn say(&self, change: impl FnOnce(&mut Holder)) {
        todo!()
    }
}

/// The shared target held for one build, until it drops.
pub(crate) struct Held {
    lock: FileLock,
    word: Word,
}

impl Held {
    /// Waits in the line for the shared target at `target`, whose lock is its log at `log`: behind each build that asked before, and before each that asks later. A place whose process is frozen leaves the target free, and then the next in the line goes past it.
    ///
    /// # Errors
    /// The build was stopped, or a file of the line cannot be used.
    pub(crate) fn wait(target: &Path, log: &Path, asks: &Asks<'_>) -> Result<Held, RunError> {
        todo!()
    }

    /// The lock, which keeps the target's log.
    pub(crate) fn lock(&self) -> &FileLock {
        todo!()
    }

    /// Says for the first time what it is: build `build` of the target.
    pub(crate) fn builds(&self, build: u64) {
        todo!()
    }

    /// What it says of itself.
    pub(crate) fn word(&self) -> &Word {
        todo!()
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        todo!()
    }
}

/// The file beside the shared target `target` in which its holder says what it is.
fn holder_file(target: &Path) -> PathBuf {
    todo!()
}

/// A place in the line, a numbered file whose lock is held until the place is given up, so the place of a process that died counts no more.
struct Place {
    line: PathBuf,
    number: u64,
    _lock: FileLock,
}

impl Place {
    /// Takes the last place in the line kept in the folder `line`, and clears the places nobody holds.
    fn last(line: &Path, stop: &Stop) -> Result<Place, RunError> {
        todo!()
    }

    /// How many places before this one are held.
    fn ahead(&self) -> Result<usize, RunError> {
        todo!()
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        todo!()
    }
}

/// Each place in the line kept in the folder `line`, with its number.
fn places(line: &Path) -> Result<Vec<(u64, PathBuf)>, RunError> {
    todo!()
}

/// The lock at `path`, waited for until `stop` stops.
fn take(path: &Path, stop: &Stop) -> Result<FileLock, RunError> {
    todo!()
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::sync::mpsc;

    use fair_os::Scratch;

    /// Asks for the target at `target` on a thread of its own, which tells what it finds ahead, then its `name` once it holds the target, and keeps it until told to let go.
    fn waiter(
        target: &Path,
        name: &'static str,
        stop: &Stop,
        held: &mpsc::Sender<&'static str>,
    ) -> (mpsc::Receiver<Ahead>, mpsc::Sender<()>) {
        todo!()
    }

    #[test]
    fn builds_take_the_target_in_the_order_they_asked_and_a_stopped_one_gives_its_place_up() {
        todo!()
    }

    #[test]
    fn a_frozen_place_keeps_a_free_target_from_nobody() {
        todo!()
    }

    fn place_count(target: &Path) -> usize {
        todo!()
    }

    #[test]
    fn a_holder_that_goes_on_shows_it_until_it_lets_go() {
        todo!()
    }
}
