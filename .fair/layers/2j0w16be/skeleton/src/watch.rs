//! Commit and checkout events: a thread reads what can give the host work on
//! each tick and says when it moved.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// A running watcher. It stops when dropped.
#[derive(Debug)]
pub(crate) struct Watcher {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Watcher {
    /// Calls `read` every `tick`, starting from `before`, and `on_move` when `moved(&before, &now)` holds.
    pub(crate) fn start<T: Send + 'static>(
        tick: Duration,
        mut before: T,
        mut read: impl FnMut() -> T + Send + 'static,
        mut moved: impl FnMut(&T, &T) -> bool + Send + 'static,
        mut on_move: impl FnMut() + Send + 'static,
    ) -> Self {
        todo!()
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        todo!()
    }
}
