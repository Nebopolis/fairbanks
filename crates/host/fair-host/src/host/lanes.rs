//! Where the owner's slow work runs: each piece on its lane, which runs one
//! piece at a time in the order the owner handed them out, on a thread of
//! its own, or as a test's queue says. A piece reads only what the owner gave
//! it and gives back one input, which the owner applies. The map from each of
//! the engine's reads to its lane is [`Lane::of_read`].

#[cfg(feature = "testing")]
use std::collections::BTreeSet;
use std::collections::{BTreeMap, VecDeque};
#[cfg(feature = "testing")]
use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use fair_base::ReadKind;
use fair_carry::{ReadLane, SeatId};
use fair_protocol::events::HostOp;

testing_pub! {
    /// A kind of slow work that a test may hold on its queue.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
    enum SlowKind {
        /// One of the engine's reads.
        Read(ReadKind),
        /// A land on the job branch.
        Land,
        /// The end of a finished job on the branch lane.
        Finish,
        /// The start of a session.
        Launch,
        /// The read of a worker's files as it hands them in.
        HandIn,
    }
}

/// What slow work runs on, one piece at a time in the order handed out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Lane {
    /// A read of one kind, which runs beside every other kind.
    Read(ReadKind),
    /// The job's checkout: lands and commits of the job's own.
    Branch,
    /// A seat's worktree and the session that works in it.
    Seat(SeatId),
    /// The sessions that hold no seat: the reader, the reviewer and the supervisor, and the runtime's list.
    Sessions,
}

impl Lane {
    /// The lane of the engine's read of `kind` that runs where `lane` says.
    pub(crate) fn of_read(kind: ReadKind, lane: ReadLane) -> Lane {
        match lane {
            ReadLane::Free => Lane::Read(kind),
            ReadLane::Worktree(seat) => Lane::Seat(seat),
        }
    }

    /// What the host does on this lane, as a fault of a piece on it names it.
    pub(crate) fn op(self) -> HostOp {
        match self {
            Lane::Read(read) => HostOp::Read { read },
            Lane::Branch => HostOp::Land,
            Lane::Seat(_) | Lane::Sessions => HostOp::Session,
        }
    }
}

/// One piece of slow work, whole: it runs, and sends its input to the owner itself.
pub(crate) type Piece = Box<dyn FnOnce() + Send>;

/// Where the owner runs a piece of slow work once it sends it.
#[derive(Clone)]
pub(crate) enum Runner {
    /// On a thread per lane, in the order sent.
    Threads(Arc<Threads>),
    /// Where and when a test says.
    #[cfg(feature = "testing")]
    Queued(SlowWork),
}

impl Runner {
    /// The runner of a release build.
    pub(crate) fn threads() -> Runner {
        Runner::Threads(Arc::default())
    }

    /// Runs `piece`, the whole of one piece of `kind` on `lane`.
    pub(crate) fn run(&self, lane: Lane, kind: Option<SlowKind>, piece: Piece) {
        match self {
            Runner::Threads(threads) => threads.run(lane, piece),
            #[cfg(feature = "testing")]
            Runner::Queued(queue) => match kind {
                Some(slow) => queue.sent(slow, piece),
                None => piece(),
            },
        }
        #[cfg(not(feature = "testing"))]
        let _ = kind;
    }

    /// Whether a call's reply waits until the work it left due ran, as a test's queue runs it.
    pub(crate) fn settles(&self) -> bool {
        match self {
            Runner::Threads(_) => false,
            #[cfg(feature = "testing")]
            Runner::Queued(_) => true,
        }
    }

    /// How many pieces in flight wait for a test to finish them.
    pub(crate) fn parked(&self) -> usize {
        match self {
            Runner::Threads(_) => 0,
            #[cfg(feature = "testing")]
            Runner::Queued(queue) => queue.parked(),
        }
    }
}

/// The lanes of a release build: each lane's pieces wait in turn, and a lane with work has one thread that runs them, which ends when its lane is empty.
#[derive(Default)]
pub(crate) struct Threads {
    lanes: Mutex<BTreeMap<Lane, VecDeque<Piece>>>,
}

impl Threads {
    /// Queues `piece` on `lane`, starting the lane's thread when none runs.
    fn run(self: &Arc<Threads>, lane: Lane, piece: Piece) {
        let mut lanes = self.lanes.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(queue) = lanes.get_mut(&lane) {
            queue.push_back(piece);
            return;
        }
        lanes.insert(lane, VecDeque::from([piece]));
        drop(lanes);
        let threads = Arc::clone(self);
        std::thread::spawn(move || threads.drain(lane));
    }

    /// Runs `lane`'s pieces in turn until it is empty.
    fn drain(&self, lane: Lane) {
        loop {
            let piece = {
                let mut lanes = self.lanes.lock().unwrap_or_else(PoisonError::into_inner);
                let Some(queue) = lanes.get_mut(&lane) else {
                    return;
                };
                let Some(piece) = queue.pop_front() else {
                    lanes.remove(&lane);
                    return;
                };
                piece
            };
            piece();
        }
    }
}

/// The slow work a test's host sends, which runs as the test says: each piece at once as it is sent, in order, or for the kinds it holds, when the test finishes it. Each result comes back to the owner as an input, as a thread's does. Clones share one queue.
#[cfg(feature = "testing")]
#[derive(Clone, Default)]
pub struct SlowWork(Arc<Mutex<Parked>>);

/// The kinds a test holds, and the pieces of them sent and not yet run, oldest first.
#[cfg(feature = "testing")]
#[derive(Default)]
struct Parked {
    held: BTreeSet<SlowKind>,
    pieces: VecDeque<(SlowKind, Piece)>,
}

#[cfg(feature = "testing")]
impl fmt::Debug for SlowWork {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let waiting = self.waiting();
        f.debug_struct("SlowWork")
            .field("waiting", &waiting)
            .finish()
    }
}

#[cfg(feature = "testing")]
impl SlowWork {
    /// Work that runs as it is sent, one piece after another.
    #[must_use]
    pub fn in_order() -> Self {
        Self::default()
    }

    /// Work whose pieces of `kinds` wait until [`SlowWork::finish`] runs them. The rest runs as it is sent.
    #[must_use]
    pub fn holding(kinds: &[SlowKind]) -> Self {
        let work = Self::default();
        work.with(|parked| parked.held.extend(kinds.iter().copied()));
        work
    }

    /// Holds the pieces of `kind` sent from now on, until [`SlowWork::finish`] runs them.
    pub fn hold(&self, kind: SlowKind) {
        self.with(|parked| parked.held.insert(kind));
    }

    fn with<T>(&self, f: impl FnOnce(&mut Parked) -> T) -> T {
        f(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// The kind of each piece that waits to be finished, oldest first.
    #[must_use]
    pub fn waiting(&self) -> Vec<SlowKind> {
        self.with(|parked| parked.pieces.iter().map(|(kind, _)| *kind).collect())
    }

    /// Runs the oldest piece of `kind` that waits, here, and says whether one did. Its result reaches the owner as an input.
    #[must_use]
    pub fn finish(&self, kind: SlowKind) -> bool {
        let piece = self.with(|parked| {
            let at = parked.pieces.iter().position(|(held, _)| *held == kind)?;
            parked.pieces.remove(at).map(|(_, piece)| piece)
        });
        match piece {
            Some(piece) => {
                piece();
                true
            }
            None => false,
        }
    }

    /// Runs `piece` now, or keeps it when the test holds its kind.
    fn sent(&self, kind: SlowKind, piece: Piece) {
        let piece = self.with(|parked| {
            if parked.held.contains(&kind) {
                parked.pieces.push_back((kind, piece));
                None
            } else {
                Some(piece)
            }
        });
        if let Some(piece) = piece {
            piece();
        }
    }

    /// How many pieces wait for the test.
    fn parked(&self) -> usize {
        self.with(|parked| parked.pieces.len())
    }
}
