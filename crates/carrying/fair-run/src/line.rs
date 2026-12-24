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
        use fair_base::Word as _;
        match &self.check {
            Some(check) => write!(f, "check {}", check.word())?,
            None => f.write_str("a command")?,
        }
        write!(f, " of the job in {}", self.job.display())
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
        let holder = holder_file(target);
        Ahead {
            holder: holder.as_path().read_record().ok().flatten(),
            logged: Disk::facts(log).ok().flatten().map(|at| at.modified()),
        }
    }

    /// How long the holder's step may take: what it says, or `unsaid`.
    pub(crate) fn within(&self, unsaid: Duration) -> Duration {
        self.holder.as_ref().map_or(unsaid, |holder| holder.within)
    }
}

impl std::fmt::Display for Ahead {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.holder {
            Some(holder) => holder.fmt(f),
            None => f.write_str("something that does not say what it is"),
        }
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
        self.say(|says| {
            says.step += 1;
            says.within = within.unwrap_or(says.within);
        });
    }

    /// Whether the build holds the target still.
    pub(crate) fn holds(&self) -> bool {
        (self.0.lock().unwrap_or_else(PoisonError::into_inner)).is_some()
    }

    /// Writes what it says once `change` made it anew. A build whose word cannot be written still builds, and is waited for as one that says nothing.
    fn say(&self, change: impl FnOnce(&mut Holder)) {
        if let Some((file, says)) = &mut *self.0.lock().unwrap_or_else(PoisonError::into_inner) {
            change(says);
            let _ = file.as_path().write_record(says);
        }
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
        let place = Place::last(&target.with_extension("line"), asks.stop)?;
        let (mut looked, mut free) = (Instant::now(), 0);
        let lock = loop {
            let ahead = place.ahead()?;
            let lock = if ahead == 0 {
                FileLock::take(log, LOCK_WAIT)?
            } else {
                thread::sleep(PLACE_WAIT);
                if looked.elapsed() < LOCK_WAIT {
                    None
                } else {
                    looked = Instant::now();
                    let lock = FileLock::take(log, Duration::ZERO)?;
                    free = if lock.is_some() { free + 1 } else { 0 };
                    // The further back a place is, the longer it looks, so the first that runs is the one to go.
                    lock.filter(|_| free >= PASSED * ahead)
                }
            };
            if asks.stop.stopped() {
                return Err(RunError(RunFault::Stopped));
            }
            if let Some(lock) = lock {
                (asks.seen)(None);
                break lock;
            }
            (asks.seen)(Some(Ahead::read(target, log)));
        };
        let says = Holder {
            job: asks.job.to_path_buf(),
            check: asks.check.clone(),
            build: 0,
            step: 0,
            within: asks.within,
        };
        let word = Word(Arc::new(Mutex::new(Some((holder_file(target), says)))));
        Ok(Held { lock, word })
    }

    /// The lock, which keeps the target's log.
    pub(crate) fn lock(&self) -> &FileLock {
        &self.lock
    }

    /// Says for the first time what it is: build `build` of the target.
    pub(crate) fn builds(&self, build: u64) {
        self.word.say(|says| says.build = build);
    }

    /// What it says of itself.
    pub(crate) fn word(&self) -> &Word {
        &self.word
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        let word = (self.word.0.lock().unwrap_or_else(PoisonError::into_inner)).take();
        if let Some((file, _)) = word {
            let _ = Disk::remove_file(&file);
        }
    }
}

/// The file beside the shared target `target` in which its holder says what it is.
fn holder_file(target: &Path) -> PathBuf {
    target.with_extension("holder")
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
        Disk::make_dir(line)?;
        let _door = take(&line.join(DOOR), stop)?;
        let mut last = 0;
        for (number, file) in places(line)? {
            if FileLock::is_held(&file) {
                last = last.max(number);
            } else {
                Disk::remove_file(&file)?;
            }
        }
        let number = last + 1;
        Ok(Place {
            line: line.to_path_buf(),
            number,
            _lock: take(&line.join(number.to_string()), stop)?,
        })
    }

    /// How many places before this one are held.
    fn ahead(&self) -> Result<usize, RunError> {
        Ok((places(&self.line)?.iter())
            .filter(|(number, file)| *number < self.number && FileLock::is_held(file))
            .count())
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = Disk::remove_file(&self.line.join(self.number.to_string()));
    }
}

/// Each place in the line kept in the folder `line`, with its number.
fn places(line: &Path) -> Result<Vec<(u64, PathBuf)>, RunError> {
    Ok((Disk::list(line)?.unwrap_or_default().iter())
        .filter_map(|entry| {
            let number = entry.name().display().to_string().parse().ok()?;
            Some((number, entry.path().to_path_buf()))
        })
        .collect())
}

/// The lock at `path`, waited for until `stop` stops.
fn take(path: &Path, stop: &Stop) -> Result<FileLock, RunError> {
    loop {
        if let Some(lock) = FileLock::take(path, LOCK_WAIT)? {
            return Ok(lock);
        }
        if stop.stopped() {
            return Err(RunError(RunFault::Stopped));
        }
    }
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
        let (target, stop, held) = (target.to_path_buf(), stop.clone(), held.clone());
        let (looks, seen) = mpsc::channel();
        let (go, let_go) = mpsc::channel::<()>();
        thread::spawn(move || {
            let asks = Asks {
                job: Path::new(name),
                check: None,
                within: Duration::from_secs(5),
                stop: &stop,
                seen: &|ahead| {
                    let _ = ahead.map(|ahead| looks.send(ahead));
                },
            };
            let Ok(target) = Held::wait(&target, &target.join("log"), &asks) else {
                return;
            };
            target.builds(1);
            let _ = held.send(name);
            let _ = let_go.recv();
        });
        (seen, go)
    }

    #[test]
    fn builds_take_the_target_in_the_order_they_asked_and_a_stopped_one_gives_its_place_up() {
        let scratch = Scratch::new().unwrap();
        let target = scratch.path().join("target");
        Disk::make_dir(&target).unwrap();
        let (tell, held) = mpsc::channel();
        let (stop, stopped) = (Stop::default(), Stop::default());

        let (_, first) = waiter(&target, "first", &stop, &tell);
        assert_eq!(held.recv().unwrap(), "first");
        let (seen, _second) = waiter(&target, "second", &stopped, &tell);
        let ahead = seen.recv().unwrap();
        assert_eq!(ahead.to_string(), "a command of the job in first");
        assert_eq!(ahead.within(Duration::ZERO), Duration::from_secs(5));
        let (seen, third) = waiter(&target, "third", &stop, &tell);
        seen.recv().unwrap();
        let (seen, fourth) = waiter(&target, "fourth", &stop, &tell);
        seen.recv().unwrap();

        stopped.stop();
        drop(first);
        assert_eq!(held.recv().unwrap(), "third");
        drop(third);
        assert_eq!(held.recv().unwrap(), "fourth");
        drop(fourth);
    }

    #[test]
    fn a_frozen_place_keeps_a_free_target_from_nobody() {
        let scratch = Scratch::new().unwrap();
        let target = scratch.path().join("target");
        Disk::make_dir(&target).unwrap();
        // A process that is frozen keeps its place, and looks at nothing.
        let stop = Stop::default();
        let frozen = Place::last(&target.with_extension("line"), &stop).unwrap();
        let (tell, held) = mpsc::channel();
        let (_, second) = waiter(&target, "second", &stop, &tell);
        while place_count(&target) < 2 {
            thread::sleep(PLACE_WAIT);
        }
        let (_, third) = waiter(&target, "third", &stop, &tell);

        let within = Duration::from_secs(20);
        assert_eq!(held.recv_timeout(within).unwrap(), "second");
        drop(second);
        assert_eq!(held.recv_timeout(within).unwrap(), "third");
        drop(third);
        drop(frozen);
    }

    fn place_count(target: &Path) -> usize {
        places(&target.with_extension("line")).unwrap().len()
    }

    #[test]
    fn a_holder_that_goes_on_shows_it_until_it_lets_go() {
        let scratch = Scratch::new().unwrap();
        let target = scratch.path().join("target");
        Disk::make_dir(&target).unwrap();
        let log = target.join("log");
        let asks = Asks {
            job: Path::new("job"),
            check: None,
            within: Duration::from_secs(5),
            stop: &Stop::default(),
            seen: &|_| {},
        };
        let held = Held::wait(&target, &log, &asks).unwrap();
        held.builds(1);
        let first = Ahead::read(&target, &log);
        let word = held.word().clone();
        word.step(None);
        let next = Ahead::read(&target, &log);
        assert_ne!(next, first);
        assert_eq!(next.within(Duration::ZERO), Duration::from_secs(5));
        word.step(Some(Duration::from_secs(9)));
        let next = Ahead::read(&target, &log);
        assert_eq!(next.within(Duration::ZERO), Duration::from_secs(9));

        drop(held);
        word.step(None);
        assert_eq!(
            Ahead::read(&target, &log).within(Duration::ZERO),
            Duration::ZERO
        );
    }
}
