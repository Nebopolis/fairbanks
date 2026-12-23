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
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        let thread = thread::spawn(move || {
            while !stopped.load(Ordering::Relaxed) {
                thread::sleep(tick);
                if stopped.load(Ordering::Relaxed) {
                    break;
                }
                let now = read();
                if moved(&before, &now) {
                    on_move();
                }
                before = now;
            }
        });
        Self {
            stop,
            thread: Some(thread),
        }
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
