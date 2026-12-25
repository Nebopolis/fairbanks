//! The job's event log: the events the host has recorded, kept in memory and
//! in `events.jsonl`, how each one is recorded, closed, shown and compacted
//! away, and the feeds that carry them. The host keeps the protocol's own
//! records, with no type beside them: an event records a fact once, and a
//! ruling on an event is an event of its own.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::mpsc::Sender;

use fair_os::LineLog as _;
use serde::{Deserialize, Serialize};

use crate::Error;
use crate::state::{Runtime, RuntimeEntry};
use fair_agent::SessionId;
use fair_base::Speaker;
use fair_carry::{Carrying, SeatId, TaskHolder};
use fair_protocol::EventId;
use fair_protocol::events::{Event, EventChoice, Fact, FeedItem, Question, Ruled, Told};
use fair_protocol::views::{Details, EventWaits};

/// Whether `question` is one of the task `seat` holds, which decides who hears its answer and who may wait on it: by the task it was asked on, and for a question logged without one, by the seat it names or else by its tile.
pub(crate) fn asked_on_task_of(question: &Question, carrying: &Carrying, seat: SeatId) -> bool {
    todo!()
}

/// An event as the host's log keeps it: the event, whether a choice of the host's own on it (a question, a stall, the supervisor's hold) still stands, and the choices the host offers on it. What the event waits on is `Events::waits`, which adds the engine's decision it opened.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct EventRecord {
    event: Event,
    #[serde(rename = "open")]
    host_chooses: bool,
    offers: Vec<EventChoice>,
}

impl EventRecord {
    /// `event`, raised now, waiting on the host's own choice until one of `offers` is made when any.
    fn raised(event: Event, offers: Vec<EventChoice>) -> EventRecord {
        todo!()
    }

    /// The event.
    pub(crate) fn event(&self) -> &Event {
        todo!()
    }

    /// Whether a choice of the host's own on it still stands, whatever engine decision it opened.
    pub(crate) fn host_chooses(&self) -> bool {
        todo!()
    }

    /// The choices the host offers on it.
    pub(crate) fn offers(&self) -> &[EventChoice] {
        todo!()
    }

    /// The host's own choice on it is done.
    fn close(&mut self) {
        todo!()
    }
}

/// One line of the event log.
#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "line", rename_all = "snake_case")]
enum LogLine {
    Raised(EventRecord),
    Closed { id: EventId },
}

impl LogLine {
    /// Applies the line to `list`, as a read of the log, a replay and a record do alike.
    fn apply(self, list: &mut Vec<Arc<EventRecord>>) {
        todo!()
    }
}

/// A line of the event log with its number, which grows by one per line, so a restart appends only the lines of the state file's outbox the log lacks.
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Line {
    #[serde(default)]
    n: u64,
    #[serde(flatten)]
    line: LogLine,
}

/// The feeds that carry what the host records and tells: each non-worker session's, with whom it speaks as, which picks the events it hears, and each worker's by its session id. A feed is a connection, so no move or save holds it.
#[derive(Default)]
pub(crate) struct Feeds {
    listeners: Vec<(Speaker, Sender<FeedItem>)>,
    workers: BTreeMap<SessionId, Sender<FeedItem>>,
    /// What connected workers are told, which goes once its move is saved.
    told: Vec<(SessionId, Told)>,
}

impl Feeds {
    /// Adds a feed that carries the events its session hears.
    pub(crate) fn listen(&mut self, speaker: Speaker, feed: Sender<FeedItem>) {
        todo!()
    }

    /// Makes `feed` the worker's feed.
    pub(crate) fn connect(&mut self, worker: &SessionId, feed: Sender<FeedItem>) {
        todo!()
    }

    /// Holds `told` for the worker's feed until the move that tells it is saved.
    pub(crate) fn tell(&mut self, worker: &SessionId, told: Told) {
        todo!()
    }

    /// Sends what was told since the last save, which has now saved, and gives back each line a feed that went did not take; that feed is dropped.
    pub(crate) fn saved(&mut self) -> Vec<(SessionId, Told)> {
        todo!()
    }

    /// Sends `told`, already saved, on the worker's feed, and gives it back when no feed takes it; a feed that went is dropped.
    pub(crate) fn hand(&mut self, worker: &SessionId, told: Told) -> Option<Told> {
        todo!()
    }

    /// Drops every feed, so nothing the host sends keeps a session open.
    pub(crate) fn close(&mut self) {
        todo!()
    }

    /// Tells every feed that is not a worker's that a save failed with `failed`.
    pub(crate) fn save_failed(&mut self, failed: &Error) {
        todo!()
    }

    /// Carries on the feeds it reaches the event `line` records.
    fn send(&mut self, line: &Line) {
        todo!()
    }
}

/// How the next drain brings the log up to the list.
#[derive(Clone, Copy)]
enum Drain {
    /// It appends the pending lines.
    Append,
    /// A compact dropped events, so it writes the list whole.
    Rewrite,
}

/// The events recorded so far, in order, with the lines the log does not hold yet.
#[derive(Clone)]
pub(crate) struct Events {
    list: Arc<Vec<Arc<EventRecord>>>,
    /// The lines the log does not hold yet, oldest first.
    pending: Vec<Line>,
    /// The number of the newest line, in the log or pending.
    last: u64,
    /// The number of the newest line the log holds.
    logged: u64,
    drain: Drain,
}

impl Events {
    /// A log with no events, as a job that starts fresh holds.
    pub(crate) fn empty() -> Self {
        todo!()
    }

    /// The event log as the runtime state holds it.
    pub(crate) fn read(runtime: &Runtime) -> Result<Self, Error> {
        todo!()
    }

    /// Takes the lines of a state file's outbox that the log does not hold yet, to append with the next lines.
    pub(crate) fn replay(&mut self, outbox: Vec<Line>) {
        todo!()
    }

    /// The lines the log does not hold yet, which a save keeps with the state.
    pub(crate) fn pending(&self) -> &[Line] {
        todo!()
    }

    /// Records `line`, applied, to append once the state that made it is saved.
    fn push(&mut self, line: LogLine) {
        todo!()
    }

    /// Brings the log in `file` up to the list: it appends the pending lines, or after a compact writes the list whole, each line under the newest number so far. Each pending line goes on the feeds it reaches once the log holds it. What the log cannot take stays for the next drain.
    pub(crate) fn drain(&mut self, feeds: &mut Feeds, file: &Runtime) -> Result<(), Error> {
        todo!()
    }

    /// Records `fact` as an event, open until one of `offers` is made when it offers any, and gives its id. The log takes it, and the feeds it reaches carry it, once the state that recorded it is saved.
    pub(crate) fn record(&mut self, fact: Fact, offers: Vec<EventChoice>) -> EventId {
        todo!()
    }

    /// Records the ruling `ruled` as an event, refused when it reverses an event that records no ruling.
    pub(crate) fn ruled(&mut self, ruled: Ruled) -> Result<EventId, Error> {
        todo!()
    }

    /// Each open question, oldest first.
    pub(crate) fn open_questions(&self) -> impl Iterator<Item = (EventId, &Question)> {
        todo!()
    }

    /// Closes an open event.
    pub(crate) fn close(&mut self, id: EventId) {
        todo!()
    }

    /// Keeps, as a settle is recorded, each event a reader can still need: each event from `from` on, every one when none, and each after `stepped`, a stepping session's mark, and at any age each event that is open or holds a ruling.
    pub(crate) fn compact(&mut self, from: Option<EventId>, stepped: Option<EventId>) {
        todo!()
    }

    /// Ends the log with its job: only the newest event stays, closed, so the next job's events take later ids; the log in `file` is written whole.
    pub(crate) fn end(&mut self, file: &Runtime) -> Result<(), Error> {
        todo!()
    }

    /// The event `id`, while the log holds it.
    pub(crate) fn find(&self, id: EventId) -> Option<&EventRecord> {
        todo!()
    }

    /// Each event the log holds, oldest first.
    pub(crate) fn iter(&self) -> impl DoubleEndedIterator<Item = &EventRecord> + ExactSizeIterator {
        todo!()
    }

    /// The newest event, none when the log has recorded none. A compact keeps the newest event, so `record` never gives an id out twice.
    pub(crate) fn newest(&self) -> Option<EventId> {
        todo!()
    }

    /// The events after `since`, every one when none.
    pub(crate) fn since(&self, since: Option<EventId>) -> Vec<Event> {
        todo!()
    }

    /// What the event `id` waits on: the engine's decision it opened while `slot` still waits on it, else the host's own choices while they stand, else nothing. `slot` is none where no engine state is read.
    pub(crate) fn waits(&self, id: EventId, slot: Option<fair_carry::SlotView<'_>>) -> EventWaits {
        todo!()
    }

    /// The events that wait on a choice or an answer, oldest first.
    pub(crate) fn open(
        &self,
        slot: Option<fair_carry::SlotView<'_>>,
    ) -> impl Iterator<Item = &EventRecord> {
        todo!()
    }

    fn waits_of(record: &EventRecord, slot: Option<fair_carry::SlotView<'_>>) -> EventWaits {
        todo!()
    }

    /// What `show` answers for an event, with what it waits on, or for the id of one a compact dropped.
    pub(crate) fn show(&self, id: EventId, slot: fair_carry::SlotView<'_>) -> Option<Details> {
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fair_os::{Disk, Scratch};
    use fair_protocol::events::{Ruling, Stall};

    #[test]
    fn a_replayed_outbox_adds_only_the_lines_a_compacted_log_lacks() {
        todo!()
    }
}
