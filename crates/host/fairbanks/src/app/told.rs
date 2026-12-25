//! How far a long command is, said on standard error while it works.

use std::io::{self, Write as _};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// How long a command works before it says how far it is, and how often it says so again.
const EVERY: Duration = Duration::from_secs(5);

/// Pieces of one command's work, counted as they are done.
pub(crate) struct Told {
    /// What the command is doing.
    what: &'static str,
    count: usize,
    done: AtomicUsize,
    last: Mutex<Instant>,
}

impl Told {
    pub(crate) fn over(what: &'static str, count: usize) -> Told {
        Told {
            what,
            count,
            done: AtomicUsize::new(0),
            last: Mutex::new(Instant::now()),
        }
    }

    /// Counts one more piece as done, and says how many are where nothing was said for a while.
    pub(crate) fn done(&self) {
        let done = self.done.fetch_add(1, Ordering::Relaxed) + 1;
        let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        if last.elapsed() >= EVERY {
            *last = Instant::now();
            // A closed standard error stops no work.
            let _ = writeln!(
                io::stderr(),
                "{}: {done} of {} done...",
                self.what,
                self.count
            );
        }
    }
}

/// Works on a check one piece on each core, and says how many are done while that takes long.
pub(crate) fn goals(count: usize, one: &(dyn Fn(usize) + Sync)) {
    let told = Told::over("checking the design", count);
    fair_os::on_each_core(count, &|nth| {
        one(nth);
        told.done();
    });
}
