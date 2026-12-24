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
    match (&question.asker, question.seat) {
        (Some(asker), _) => {
            carrying.task_of(seat) == Some(asker.task)
                && (carrying.slot().change()).is_some_and(|change| change.id() == asker.change)
        }
        (None, Some(asked)) => asked == seat,
        (None, None) => carrying.slot().tile_held(TaskHolder::Seat(seat)) == Some(&question.tile),
    }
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
        EventRecord {
            host_chooses: !offers.is_empty(),
            event,
            offers,
        }
    }

    /// The event.
    pub(crate) fn event(&self) -> &Event {
        &self.event
    }

    /// Whether a choice of the host's own on it still stands, whatever engine decision it opened.
    pub(crate) fn host_chooses(&self) -> bool {
        self.host_chooses
    }

    /// The choices the host offers on it.
    pub(crate) fn offers(&self) -> &[EventChoice] {
        &self.offers
    }

    /// The host's own choice on it is done.
    fn close(&mut self) {
        self.host_chooses = false;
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
        match self {
            Self::Raised(record) => list.push(Arc::new(record)),
            Self::Closed { id } => {
                if let Some(record) = (list.iter_mut()).find(|record| record.event().id() == id) {
                    Arc::make_mut(record).close();
                }
            }
        }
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
        self.listeners.push((speaker, feed));
    }

    /// Makes `feed` the worker's feed.
    pub(crate) fn connect(&mut self, worker: &SessionId, feed: Sender<FeedItem>) {
        self.workers.insert(worker.to_owned(), feed);
    }

    /// Holds `told` for the worker's feed until the move that tells it is saved.
    pub(crate) fn tell(&mut self, worker: &SessionId, told: Told) {
        self.told.push((worker.to_owned(), told));
    }

    /// Sends what was told since the last save, which has now saved, and gives back each line a feed that went did not take; that feed is dropped.
    pub(crate) fn saved(&mut self) -> Vec<(SessionId, Told)> {
        std::mem::take(&mut self.told)
            .into_iter()
            .filter_map(|(worker, told)| {
                let untaken = self.hand(&worker, told)?;
                Some((worker, untaken))
            })
            .collect()
    }

    /// Sends `told`, already saved, on the worker's feed, and gives it back when no feed takes it; a feed that went is dropped.
    pub(crate) fn hand(&mut self, worker: &SessionId, told: Told) -> Option<Told> {
        let Some(feed) = self.workers.get(worker) else {
            return Some(told);
        };
        let gone = feed.send(FeedItem::Worker(told)).err()?;
        self.workers.remove(worker);
        gone.0.into_worker()
    }

    /// Drops every feed, so nothing the host sends keeps a session open.
    pub(crate) fn close(&mut self) {
        self.listeners.clear();
        self.workers.clear();
    }

    /// Tells every feed that is not a worker's that a save failed with `failed`.
    pub(crate) fn save_failed(&mut self, failed: &Error) {
        let item = FeedItem::Unsaved(fair_base::SaidFailure::of(failed));
        (self.listeners).retain(|(_, f)| f.send(item.clone()).is_ok());
    }

    /// Carries on the feeds it reaches the event `line` records.
    fn send(&mut self, line: &Line) {
        let LogLine::Raised(record) = &line.line else {
            return;
        };
        let event = record.event();
        let item = FeedItem::Raised(event.clone());
        (self.listeners)
            .retain(|(speaker, f)| !event.reaches(*speaker) || f.send(item.clone()).is_ok());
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
        Self {
            list: Arc::new(Vec::new()),
            pending: Vec::new(),
            last: 0,
            logged: 0,
            drain: Drain::Append,
        }
    }

    /// The event log as the runtime state holds it.
    pub(crate) fn read(runtime: &Runtime) -> Result<Self, Error> {
        let mut events = Self::empty();
        for line in runtime.entry(RuntimeEntry::Events).read_lines::<Line>()? {
            events.last = events.last.max(line.n);
            line.line.apply(Arc::make_mut(&mut events.list));
        }
        events.logged = events.last;
        Ok(events)
    }

    /// Takes the lines of a state file's outbox that the log does not hold yet, to append with the next lines.
    pub(crate) fn replay(&mut self, outbox: Vec<Line>) {
        for line in outbox.into_iter().filter(|l| l.n > self.logged) {
            self.last = self.last.max(line.n);
            line.line.clone().apply(Arc::make_mut(&mut self.list));
            self.pending.push(line);
        }
    }

    /// The lines the log does not hold yet, which a save keeps with the state.
    pub(crate) fn pending(&self) -> &[Line] {
        &self.pending
    }

    /// Records `line`, applied, to append once the state that made it is saved.
    fn push(&mut self, line: LogLine) {
        self.last = self.last.wrapping_add(1);
        line.clone().apply(Arc::make_mut(&mut self.list));
        self.pending.push(Line { n: self.last, line });
    }

    /// Brings the log in `file` up to the list: it appends the pending lines, or after a compact writes the list whole, each line under the newest number so far. Each pending line goes on the feeds it reaches once the log holds it. What the log cannot take stays for the next drain.
    pub(crate) fn drain(&mut self, feeds: &mut Feeds, file: &Runtime) -> Result<(), Error> {
        if let Drain::Rewrite = self.drain {
            let lines: Vec<Line> = (self.list.iter())
                .map(|record| Line {
                    n: self.last,
                    line: LogLine::Raised(EventRecord::clone(record)),
                })
                .collect();
            file.entry(RuntimeEntry::Events).replace_lines(&lines)?;
            self.drain = Drain::Append;
            for line in std::mem::take(&mut self.pending) {
                if line.n > self.logged {
                    feeds.send(&line);
                }
            }
            self.logged = self.last;
            return Ok(());
        }
        let mut lines = std::mem::take(&mut self.pending).into_iter();
        for line in lines.by_ref() {
            if line.n <= self.logged {
                continue;
            }
            if let Err(err) = file.entry(RuntimeEntry::Events).append_line(&line) {
                self.pending.push(line);
                self.pending.extend(lines);
                return Err(err.into());
            }
            self.logged = line.n;
            feeds.send(&line);
        }
        Ok(())
    }

    /// Records `fact` as an event, open until one of `offers` is made when it offers any, and gives its id. The log takes it, and the feeds it reaches carry it, once the state that recorded it is saved.
    pub(crate) fn record(&mut self, fact: Fact, offers: Vec<EventChoice>) -> EventId {
        let id = self.newest().map_or(EventId::FIRST, EventId::next);
        self.push(LogLine::Raised(EventRecord::raised(
            Event::new(id, fact),
            offers,
        )));
        id
    }

    /// Records the ruling `ruled` as an event, refused when it reverses an event that records no ruling.
    pub(crate) fn ruled(&mut self, ruled: Ruled) -> Result<EventId, Error> {
        if let Some(earlier) = ruled.reverses
            && (self.find(earlier)).is_none_or(|record| record.event().fact().as_ruled().is_none())
        {
            return Err(Error::from(fair_protocol::CallRefused::NothingToReverse(
                earlier,
            )));
        }
        Ok(self.record(Fact::Ruled(ruled), Vec::new()))
    }

    /// Each open question, oldest first.
    pub(crate) fn open_questions(&self) -> impl Iterator<Item = (EventId, &Question)> {
        (self.iter())
            .filter(|record| record.host_chooses())
            .filter_map(|record| Some((record.event().id(), record.event().fact().as_asked()?)))
    }

    /// Closes an open event.
    pub(crate) fn close(&mut self, id: EventId) {
        if self.find(id).is_some_and(EventRecord::host_chooses) {
            self.push(LogLine::Closed { id });
        }
    }

    /// Keeps, as a settle is recorded, each event a reader can still need: each event from `from` on, every one when none, and each after `stepped`, a stepping session's mark, and at any age each event that is open or holds a ruling.
    pub(crate) fn compact(&mut self, from: Option<EventId>, stepped: Option<EventId>) {
        let keep = |record: &EventRecord| {
            let id = record.event().id();
            from.is_none_or(|from| id >= from)
                || stepped.is_some_and(|heard| id > heard)
                || record.host_chooses()
                || record.event().fact().as_ruled().is_some()
        };
        Arc::make_mut(&mut self.list).retain(|record| keep(record));
        self.drain = Drain::Rewrite;
    }

    /// Ends the log with its job: only the newest event stays, closed, so the next job's events take later ids; the log in `file` is written whole.
    pub(crate) fn end(&mut self, file: &Runtime) -> Result<(), Error> {
        let list = Arc::make_mut(&mut self.list);
        let newest = list.pop();
        list.clear();
        self.pending.clear();
        if let Some(mut newest) = newest {
            Arc::make_mut(&mut newest).close();
            list.push(newest);
        }
        self.drain = Drain::Rewrite;
        let mut feeds = Feeds::default();
        self.drain(&mut feeds, file)
    }

    /// The event `id`, while the log holds it.
    pub(crate) fn find(&self, id: EventId) -> Option<&EventRecord> {
        self.iter().find(|record| record.event().id() == id)
    }

    /// Each event the log holds, oldest first.
    pub(crate) fn iter(&self) -> impl DoubleEndedIterator<Item = &EventRecord> + ExactSizeIterator {
        self.list.iter().map(|record| &**record)
    }

    /// The newest event, none when the log has recorded none. A compact keeps the newest event, so `record` never gives an id out twice.
    pub(crate) fn newest(&self) -> Option<EventId> {
        self.list.last().map(|record| record.event().id())
    }

    /// The events after `since`, every one when none.
    pub(crate) fn since(&self, since: Option<EventId>) -> Vec<Event> {
        self.iter()
            .map(EventRecord::event)
            .filter(|event| since.is_none_or(|since| event.id() > since))
            .cloned()
            .collect()
    }

    /// What the event `id` waits on: the engine's decision it opened while `slot` still waits on it, else the host's own choices while they stand, else nothing. `slot` is none where no engine state is read.
    pub(crate) fn waits(&self, id: EventId, slot: Option<fair_carry::SlotView<'_>>) -> EventWaits {
        self.find(id)
            .map_or(EventWaits::Nothing, |record| Self::waits_of(record, slot))
    }

    /// The events that wait on a choice or an answer, oldest first.
    pub(crate) fn open(
        &self,
        slot: Option<fair_carry::SlotView<'_>>,
    ) -> impl Iterator<Item = &EventRecord> {
        self.iter()
            .filter(move |record| Self::waits_of(record, slot).is_open())
    }

    fn waits_of(record: &EventRecord, slot: Option<fair_carry::SlotView<'_>>) -> EventWaits {
        if let Some(decision) = slot.and_then(|slot| record.event().fact().opened(&slot)) {
            EventWaits::Decision(decision)
        } else if record.host_chooses() {
            EventWaits::Choices(record.offers().to_vec())
        } else {
            EventWaits::Nothing
        }
    }

    /// What `show` answers for an event, with what it waits on, or for the id of one a compact dropped.
    pub(crate) fn show(&self, id: EventId, slot: fair_carry::SlotView<'_>) -> Option<Details> {
        let Some(record) = self.find(id) else {
            return (self.newest().is_some_and(|newest| id <= newest))
                .then_some(Details::Compacted(id));
        };
        Some(Details::Event {
            event: record.event().clone(),
            waits: Self::waits_of(record, Some(slot)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fair_os::{Disk, Scratch};
    use fair_protocol::events::{Ruling, Stall};

    #[test]
    fn a_replayed_outbox_adds_only_the_lines_a_compacted_log_lacks() {
        let temp = Scratch::new().unwrap();
        Disk::make_dir(fair_base::RuntimeDir::of(temp.path()).path()).unwrap();
        let runtime = Runtime::open(temp.path());
        let mut feeds = Feeds::default();
        let mut events = Events::read(&runtime).unwrap();
        let worker: SessionId = "worker-1".parse().unwrap();
        let asked = events.record(
            Fact::Stalled {
                worker: worker.clone(),
                stall: Stall::Idle,
            },
            vec![EventChoice::Wake],
        );
        let settled = events.record(
            Fact::Stalled {
                worker: worker.clone(),
                stall: Stall::Idle,
            },
            Vec::new(),
        );
        events.record(
            Fact::Stalled {
                worker,
                stall: Stall::Idle,
            },
            Vec::new(),
        );
        events.compact(Some(settled), None);
        events.drain(&mut feeds, &runtime).unwrap();
        let ruled = events
            .ruled(Ruled {
                by: Speaker::Person,
                made: Ruling::Chose {
                    event: asked,
                    choice: EventChoice::Wake,
                },
                why: None,
                reverses: None,
            })
            .unwrap();
        events.close(asked);
        // A save kept both lines, and the host ended once the log took the first.
        let outbox = events.pending().to_vec();
        runtime
            .entry(RuntimeEntry::Events)
            .append_line(&outbox[0])
            .unwrap();

        for _ in 0..2 {
            let mut read = Events::read(&runtime).unwrap();
            read.replay(outbox.clone());
            read.drain(&mut feeds, &runtime).unwrap();
        }

        let read = Events::read(&runtime).unwrap();
        let shown = read.find(asked).unwrap();
        assert!(!shown.host_chooses());
        assert!(read.find(ruled).is_some());
    }
}
