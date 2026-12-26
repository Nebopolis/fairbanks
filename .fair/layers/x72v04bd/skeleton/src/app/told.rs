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
        todo!()
    }

    /// Counts one more piece as done, and says how many are where nothing was said for a while.
    pub(crate) fn done(&self) {
        todo!()
    }
}

/// Works on a check one piece on each core, and says how many are done while that takes long.
pub(crate) fn goals(count: usize, one: &(dyn Fn(usize) + Sync)) {
    todo!()
}
