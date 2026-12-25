//! The protocol's own ids: an event of the host's log, and what `show`
//! names. Every other id that crosses is its owner's, read through its
//! owner's parse as the call arrives.

use std::fmt;
use std::num::NonZeroU64;
use std::str::FromStr;

use fair_base::{SaidFailure, Unparsed};

/// An event of a host's log, `e12`: its number in the log, from 1, which `show`, `answer` and `decide` take. "From the start of the log" is no event, so it is the absence of one.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    fair_base::Leaf,
    fair_base::Numbered,
    fair_base::TextSchema,
)]
#[numbered(prefix = "e", what = "event")]
pub struct EventId(NonZeroU64);

impl EventId {
    /// The first event of a log.
    pub const FIRST: EventId = EventId(NonZeroU64::MIN);

    /// The event after it.
    #[must_use]
    pub const fn next(self) -> EventId {
        todo!()
    }

    /// Its number in the log, from 1.
    #[must_use]
    pub const fn seq(self) -> u64 {
        todo!()
    }
}

/// What `show` names: the open rows, an event, a change or a worker, each by its owner's id, written as one word and read as the call arrives through each owner's parse in turn.
#[derive(
    Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, fair_base::TextSchema,
)]
#[serde(try_from = "String", into = "String")]
pub enum ShowOf {
    /// One page of the open rows.
    Rows,
    /// An event.
    Event(EventId),
    /// A change, running or landed.
    Change(fair_carry::ChangeId),
    /// A worker, by its session.
    Worker(fair_agent::SessionId),
}

/// The word, read through the owners' parses.
impl TryFrom<String> for ShowOf {
    type Error = crate::Error;

    fn try_from(word: String) -> Result<ShowOf, crate::Error> {
        todo!()
    }
}

/// The word it is written as.
impl From<ShowOf> for String {
    fn from(of: ShowOf) -> String {
        todo!()
    }
}

/// A work slot an external host opens: a seat (`s0`), a reader (`reader1`), or a reviewer (`review1`).
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    fair_base::TextSchema,
)]
#[serde(try_from = "String", into = "String")]
pub enum SlotId {
    /// A task seat.
    Seat(fair_carry::SeatId),
    /// A commit reader.
    Reader(u64),
    /// A reviewer.
    Reviewer(fair_carry::ReviewerId),
}

impl SlotId {
    /// The kind of work this slot performs.
    #[must_use]
    pub const fn kind(self) -> crate::views::SlotKind {
        todo!()
    }
}

impl fmt::Display for SlotId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

impl fair_base::Text for SlotId {}

impl FromStr for SlotId {
    type Err = Unparsed;

    fn from_str(word: &str) -> Result<SlotId, Unparsed> {
        todo!()
    }
}

impl TryFrom<String> for SlotId {
    type Error = crate::Error;

    fn try_from(word: String) -> Result<SlotId, crate::Error> {
        todo!()
    }
}

impl From<SlotId> for String {
    fn from(slot: SlotId) -> String {
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use fair_form::{Format as _, Json};

    use super::*;

    #[test]
    fn show_of_round_trips_each_kind() {
        todo!()
    }

    #[test]
    fn show_of_refuses_unprefixed_unknown_word() {
        todo!()
    }

    #[test]
    fn slot_id_round_trips_and_rejects_invalid_words() {
        todo!()
    }
}
