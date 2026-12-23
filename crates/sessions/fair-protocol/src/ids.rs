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
        EventId(self.0.saturating_add(1))
    }

    /// Its number in the log, from 1.
    #[must_use]
    pub const fn seq(self) -> u64 {
        self.0.get()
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
        if word == "rows" {
            return Ok(ShowOf::Rows);
        }
        if let Ok(event) = word.parse::<EventId>() {
            return Ok(ShowOf::Event(event));
        }
        if let Ok(change) = word.parse::<fair_carry::ChangeId>() {
            return Ok(ShowOf::Change(change));
        }
        if let Some(rest) = word.strip_prefix("worker:")
            && let Ok(worker) = rest.parse::<fair_agent::SessionId>()
        {
            return Ok(ShowOf::Worker(worker));
        }
        Err(crate::Error::Invalid(crate::Unread::Misnamed(
            SaidFailure::of(&Unparsed::new(
                "rows, e<n>, c<n>, or worker:<session>",
                &word,
            )),
        )))
    }
}

/// The word it is written as.
impl From<ShowOf> for String {
    fn from(of: ShowOf) -> String {
        match of {
            ShowOf::Rows => "rows".to_owned(),
            ShowOf::Event(event) => event.to_string(),
            ShowOf::Change(change) => change.to_string(),
            ShowOf::Worker(worker) => format!("worker:{}", worker.as_str()),
        }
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
        match self {
            SlotId::Seat(_) => crate::views::SlotKind::Task,
            SlotId::Reader(_) => crate::views::SlotKind::Reader,
            SlotId::Reviewer(_) => crate::views::SlotKind::Reviewer,
        }
    }
}

impl fmt::Display for SlotId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SlotId::Seat(seat) => seat.fmt(f),
            SlotId::Reader(no) => write!(f, "reader{no}"),
            SlotId::Reviewer(reviewer) => reviewer.fmt(f),
        }
    }
}

impl fair_base::Text for SlotId {}

impl FromStr for SlotId {
    type Err = Unparsed;

    fn from_str(word: &str) -> Result<SlotId, Unparsed> {
        if let Ok(seat) = word.parse::<fair_carry::SeatId>() {
            return Ok(SlotId::Seat(seat));
        }
        if let Some(rest) = word.strip_prefix("reader")
            && !rest.is_empty()
            && rest.bytes().all(|b| b.is_ascii_digit())
            && (rest == "0" || !rest.starts_with('0'))
            && let Ok(no) = rest.parse::<u64>()
        {
            return Ok(SlotId::Reader(no));
        }
        if let Ok(reviewer) = word.parse::<fair_carry::ReviewerId>() {
            return Ok(SlotId::Reviewer(reviewer));
        }
        Err(Unparsed::new(
            "slot id (s<n>, reader<n>, or review<n>)",
            word,
        ))
    }
}

impl TryFrom<String> for SlotId {
    type Error = crate::Error;

    fn try_from(word: String) -> Result<SlotId, crate::Error> {
        word.parse().map_err(crate::Error::from)
    }
}

impl From<SlotId> for String {
    fn from(slot: SlotId) -> String {
        slot.to_string()
    }
}

#[cfg(test)]
mod tests {
    use fair_form::{Format as _, Json};

    use super::*;

    #[test]
    fn show_of_round_trips_each_kind() {
        let cases = [
            ("rows", ShowOf::Rows),
            ("e1", ShowOf::Event(EventId::FIRST)),
            ("c3", ShowOf::Change("c3".parse().unwrap())),
            (
                "worker:worker-1",
                ShowOf::Worker("worker-1".parse().unwrap()),
            ),
        ];
        for (word, expected) in cases {
            let text = format!(r#""{word}""#);
            let Json(read) = Json::<ShowOf>::read_bytes(text.as_bytes()).unwrap();
            assert_eq!(read, expected);
            assert_eq!(fair_form::Whole::printed(&Json(&read)).0, text);
        }
    }

    #[test]
    fn show_of_refuses_unprefixed_unknown_word() {
        let err = ShowOf::try_from("not-an-id".to_owned()).unwrap_err();
        assert!(
            matches!(err, crate::Error::Invalid(crate::Unread::Misnamed(_))),
            "{err:?}"
        );
        assert!(err.to_string().contains("worker:<session>"), "{err}");
    }

    #[test]
    fn slot_id_round_trips_and_rejects_invalid_words() {
        for word in ["s0", "s12", "reader0", "reader1", "review1", "review9"] {
            let text = format!(r#""{word}""#);
            let Json(slot) = Json::<SlotId>::read_bytes(text.as_bytes()).unwrap();
            assert_eq!(slot.to_string(), word);
            assert_eq!(fair_form::Whole::printed(&Json(&slot)).0, text);
        }
        for bad in [
            "",
            "s",
            "reader",
            "reader01",
            "r1",
            "review",
            "supervisor",
            "seat",
        ] {
            assert!(bad.parse::<SlotId>().is_err(), "accepted bad slot {bad:?}");
        }
    }
}
